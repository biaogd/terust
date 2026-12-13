//! GPUI sets up the Window and Services menus. Give AppKit its own
//! selectors so it can validate window commands and insert tiling actions.
use objc2::{MainThreadMarker, rc::Retained, sel};
use objc2_app_kit::{NSApplication, NSEventModifierFlags as Flags, NSMenu};
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSUserDefaults};

pub fn prepare() {
    // Register an in-process default before AppKit builds the main menu.
    // Terust supplies its own full-screen action in View.
    let key = NSString::from_str("NSFullScreenMenuItemEverywhere");
    let disabled = NSNumber::numberWithBool(false);
    let defaults =
        NSDictionary::<NSString, objc2::runtime::AnyObject>::from_slices(&[&*key], &[&*disabled]);
    // SAFETY: the registration dictionary contains only a string and a boolean.
    unsafe {
        NSUserDefaults::standardUserDefaults().registerDefaults(&defaults);
    }
}

fn submenu(name: &str) -> Option<Retained<NSMenu>> {
    NSApplication::sharedApplication(MainThreadMarker::new()?)
        .mainMenu()?
        .itemWithTitle(&NSString::from_str(name))?
        .submenu()
}

pub(super) fn configure() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setHelpMenu(submenu("Help").as_deref());
    let app_menu = app
        .mainMenu()
        .and_then(|m| m.itemAtIndex(0))
        .and_then(|i| i.submenu());
    let window = submenu("Window");
    for (menu, name, selector, alternate) in [
        (
            &app_menu,
            "About Terust",
            sel!(orderFrontStandardAboutPanel:),
            false,
        ),
        (&app_menu, "Hide Terust", sel!(hide:), false),
        (
            &app_menu,
            "Hide Others",
            sel!(hideOtherApplications:),
            false,
        ),
        (&app_menu, "Show All", sel!(unhideAllApplications:), false),
        (&app_menu, "Quit Terust", sel!(terminate:), false),
        (&window, "Minimize", sel!(performMiniaturize:), false),
        (&window, "Minimize All", sel!(miniaturizeAll:), true),
        (&window, "Zoom", sel!(performZoom:), false),
        (&window, "Zoom All", sel!(zoomAll:), true),
        (&window, "Bring All to Front", sel!(arrangeInFront:), false),
    ] {
        if let Some(item) = menu
            .as_ref()
            .and_then(|m| m.itemWithTitle(&NSString::from_str(name)))
        {
            // SAFETY: All selectors above are AppKit actions with a single
            // sender argument. A nil target selects the current responder.
            unsafe {
                item.setTarget(None);
                item.setAction(Some(selector));
            }
            if alternate {
                item.setKeyEquivalentModifierMask(item.keyEquivalentModifierMask() | Flags::Option);
                item.setAlternate(true);
            }
        }
    }
    show_sizes(false);
}

pub(super) fn show_sizes(visible: bool) {
    if let Some(menu) = submenu("View") {
        for title in super::SIZES {
            if let Some(item) = menu.itemWithTitle(&NSString::from_str(title)) {
                item.setHidden(!visible);
            }
        }
    }
}

pub(crate) fn set_shortcut(menu: &str, title: &str, binding: &str) {
    let Some(item) = submenu(menu).and_then(|m| m.itemWithTitle(&NSString::from_str(title))) else {
        return;
    };
    let mut flags = Flags::empty();
    let mut key = String::new();
    if let Ok(k) = gpui::Keystroke::parse(binding) {
        if k.modifiers.platform {
            flags |= Flags::Command;
        }
        if k.modifiers.control {
            flags |= Flags::Control;
        }
        if k.modifiers.alt {
            flags |= Flags::Option;
        }
        if k.modifiers.shift {
            flags |= Flags::Shift;
        }
        if k.key.chars().count() == 1 {
            key = k.key;
        }
    }
    item.setKeyEquivalent(&NSString::from_str(&key));
    item.setKeyEquivalentModifierMask(flags);
}
