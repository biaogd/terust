use super::{Backend, Event, Permission, Preview};
use block2::{DynBlock, RcBlock};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send,
    rc::Retained,
    runtime::{Bool, ProtocolObject},
};
use objc2_app_kit::NSApplication;
use objc2_foundation::{
    NSArray, NSBundle, NSError, NSObject, NSObjectProtocol, NSString, NSUUID, NSUserDefaults,
    ns_string,
};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent, UNNotification,
    UNNotificationDefaultActionIdentifier, UNNotificationPresentationOptions,
    UNNotificationRequest, UNNotificationResponse, UNNotificationSetting, UNNotificationSettings,
    UNNotificationSound, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};
use std::ptr::NonNull;
use tokio::sync::mpsc::UnboundedSender;

define_class!(
    // SAFETY: NSObject has no subclass restrictions. Callbacks may arrive on
    // any queue, so the only ivar is a thread-safe sender to the GPUI thread.
    #[unsafe(super = NSObject)]
    #[name = "TerustApprovalNotificationDelegate"]
    #[ivars = UnboundedSender<Event>]
    struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn opened(
            &self,
            _: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            // SAFETY: this framework constant is an immutable NSString.
            if *response.actionIdentifier() == *unsafe { UNNotificationDefaultActionIdentifier } {
                let id = response.notification().request().identifier();
                let _ = self.ivars().send(Event::Open(id.to_string()));
            }
            done.call(());
        }

        // macOS can still consider an app with only minimized windows active.
        // Only requests that passed the visibility check are ever scheduled.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(
            &self,
            _: &UNUserNotificationCenter,
            _: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            use UNNotificationPresentationOptions as Options;
            done.call((Options::Banner | Options::List | Options::Sound,));
        }
    }
);

struct Mac {
    center: Retained<UNUserNotificationCenter>,
    // UNUserNotificationCenter holds its delegate weakly.
    delegate: Retained<Delegate>,
    main: MainThreadMarker,
}

pub(super) fn prepare(tx: UnboundedSender<Event>) -> Option<impl Backend> {
    let main = MainThreadMarker::new()?;
    // Accessing currentNotificationCenter outside a bundle can raise an
    // Objective-C exception. CLI, cargo run and tests have no notification UI.
    let bundle = NSBundle::mainBundle();
    if *bundle.bundleIdentifier()? != *ns_string!("dev.terust.desktop")
        || !bundle.bundlePath().to_string().ends_with(".app")
    {
        return None;
    }
    let center = UNUserNotificationCenter::currentNotificationCenter();
    // SAFETY: the ivars are initialized before calling NSObject's initializer.
    let delegate: Retained<Delegate> =
        unsafe { msg_send![super(Delegate::alloc().set_ivars(tx)), init] };
    center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    Some(Mac {
        center,
        delegate,
        main,
    })
}

fn preference() -> &'static NSString {
    ns_string!("TerustNotifyPendingApprovals")
}

impl Backend for Mac {
    fn enabled(&self) -> bool {
        NSUserDefaults::standardUserDefaults().boolForKey(preference())
    }

    fn save(&self, enabled: bool) {
        NSUserDefaults::standardUserDefaults().setBool_forKey(enabled, preference());
    }

    fn check(&self, generation: u64, request: bool) {
        let tx = self.delegate.ivars().clone();
        if request {
            let done = RcBlock::new(move |allowed: Bool, error: *mut NSError| {
                let result = if !error.is_null() {
                    Permission::Failed
                } else if allowed.as_bool() {
                    Permission::Ready
                } else {
                    Permission::Blocked
                };
                let _ = tx.send(Event::Permission(generation, result));
            });
            self.center
                .requestAuthorizationWithOptions_completionHandler(
                    UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                    &done,
                );
        } else {
            let done = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
                // SAFETY: Apple lends the settings object for this callback.
                let settings = unsafe { settings.as_ref() };
                let result = if settings.authorizationStatus() == UNAuthorizationStatus::Authorized
                    && settings.alertSetting() != UNNotificationSetting::Disabled
                {
                    Permission::Ready
                } else {
                    Permission::Blocked
                };
                let _ = tx.send(Event::Permission(generation, result));
            });
            self.center
                .getNotificationSettingsWithCompletionHandler(&done);
        }
    }

    fn foreground(&self) -> bool {
        let app = NSApplication::sharedApplication(self.main);
        app.isActive()
            && !app.isHidden()
            && app
                .keyWindow()
                .is_some_and(|w| w.isVisible() && !w.isMiniaturized())
    }

    fn post(&self, preview: Preview) -> String {
        let id = NSUUID::UUID().UUIDString().to_string();
        let notification = request(&id, preview);
        let tx = self.delegate.ivars().clone();
        let posted = id.clone();
        let done = RcBlock::new(move |error: *mut NSError| {
            let _ = tx.send(Event::Posted(posted.clone(), error.is_null()));
        });
        self.center
            .addNotificationRequest_withCompletionHandler(&notification, Some(&done));
        id
    }

    fn remove(&self, id: &str) {
        let ids = NSArray::from_slice(&[&*NSString::from_str(id)]);
        self.center
            .removePendingNotificationRequestsWithIdentifiers(&ids);
        self.center
            .removeDeliveredNotificationsWithIdentifiers(&ids);
    }
}

fn request(id: &str, preview: Preview) -> Retained<UNNotificationRequest> {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(&preview.title));
    content.setBody(&NSString::from_str(&preview.body));
    content.setThreadIdentifier(ns_string!("terust.mcp.approvals"));
    content.setSound(Some(&UNNotificationSound::defaultSound()));
    UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(id),
        &content,
        None,
    )
}

#[test]
fn native_request_is_immediate_grouped_and_shows_the_task() {
    use objc2::ClassType;
    // Register the Objective-C delegate and verify the request without
    // connecting to Notification Center or prompting the developer.
    let _ = Delegate::class();
    let request = request(
        "random-id",
        Preview::new("Codex", "upload_file", Some("部署 web-service"), 3),
    );
    assert_eq!(request.identifier().to_string(), "random-id");
    assert!(request.trigger().is_none());
    let content = request.content();
    assert_eq!(content.title().to_string(), "Codex · Approval required");
    assert_eq!(content.body().to_string(), "Upload file · 部署 web-service");
    assert_eq!(
        content.threadIdentifier().to_string(),
        "terust.mcp.approvals"
    );
    assert!(content.userInfo().is_empty());
    assert!(content.sound().is_some());
}
