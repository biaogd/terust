//! One notification per new approval across all windows. Preview text is
//! descriptive only. An opaque ID selects a card and can never answer it.
use super::{Changed, Key, details, queue, review};
use gpui::{App, BorrowAppContext, Global};
use std::collections::{BTreeMap, btree_map::Entry};
use tokio::sync::mpsc;

mod native;
#[cfg(test)]
mod tests;

enum Event {
    Permission(u64, Permission),
    Posted(String, bool),
    Open(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Permission {
    Checking,
    Ready,
    Blocked,
    Failed,
}

#[derive(Debug, PartialEq, Eq)]
struct Preview {
    title: String,
    body: String,
}

fn label(text: &str, limit: usize) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() || text.chars().any(|c| {
        c.is_control() || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    }) {
        return None;
    }
    Some(match text.char_indices().nth(limit) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    })
}

impl Preview {
    // Never derive a missing name from command text, host details or output.
    fn new(agent: &str, operation: &str, task: Option<&str>, id: u64) -> Self {
        let agent = label(agent, 24).unwrap_or_else(|| "MCP agent".into());
        let action = match operation {
            "exec" => "Run command",
            "run_snippet" => "Run snippet",
            "upload_file" => "Upload file",
            "write_file" => "Write file",
            "rename_file" => "Rename file",
            _ => "Review operation",
        };
        let task = task
            .and_then(|s| label(s, 80))
            .unwrap_or_else(|| format!("Task #{id}"));
        Self {
            title: format!("{agent} · Approval required"),
            body: format!("{action} · {task}"),
        }
    }
}

trait Backend {
    fn enabled(&self) -> bool;
    fn save(&self, enabled: bool);
    fn check(&self, generation: u64, request: bool);
    fn foreground(&self) -> bool;
    fn post(&self, preview: Preview) -> String;
    fn remove(&self, id: &str);
}

struct Notifications {
    backend: Box<dyn Backend>,
    enabled: bool,
    permission: Permission,
    delivery_failed: bool,
    generation: u64,
    // None records an approval already seen in the foreground or while off.
    seen: BTreeMap<Key, Option<String>>,
}

impl Global for Notifications {}

impl Notifications {
    fn check(&mut self, request: bool) {
        self.generation += 1;
        if self.enabled {
            if request {
                self.permission = Permission::Checking;
            }
            self.backend.check(self.generation, request);
        }
    }

    fn clear(&mut self) {
        for id in self.seen.values_mut().filter_map(Option::take) {
            self.backend.remove(&id);
        }
    }

    fn sync(&mut self, cx: &App) {
        let pending = queue(cx).map_or(&[][..], |q| q.pending.as_slice());
        self.seen.retain(|key, id| {
            let live = pending.contains(key);
            if !live && let Some(id) = id {
                self.backend.remove(id);
            }
            live
        });
        for &key in pending {
            let Entry::Vacant(slot) = self.seen.entry(key) else {
                continue;
            };
            if !self.enabled || self.backend.foreground() {
                slot.insert(None);
                continue;
            }
            slot.insert(match self.permission {
                // Revisit when the startup permission query returns.
                Permission::Checking => continue,
                Permission::Ready => {
                    let Some((report, job)) = details(key, cx) else {
                        continue;
                    };
                    let task = job.task.as_ref().and_then(|t| t.name.as_deref());
                    Some(self.backend.post(Preview::new(
                        &report.label,
                        &job.operation,
                        task,
                        job.id,
                    )))
                }
                Permission::Blocked | Permission::Failed => None,
            });
        }
    }

    fn find(&self, id: &str) -> Option<Key> {
        self.seen
            .iter()
            .find_map(|(key, value)| (value.as_deref() == Some(id)).then_some(*key))
    }
}

pub(crate) fn prepare() -> impl FnOnce(&mut App) {
    let (tx, mut rx) = mpsc::unbounded_channel();
    // Apple requires the delegate before applicationDidFinishLaunching.
    let backend = native::prepare(tx);
    move |cx| {
        let Some(backend) = backend else { return };
        install(backend, cx);
        cx.spawn(async move |cx| {
            while let Some(event) = rx.recv().await {
                if cx.update(|cx| handle(event, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}

fn install(backend: impl Backend + 'static, cx: &mut App) {
    let mut state = Notifications {
        enabled: backend.enabled(),
        backend: Box::new(backend),
        permission: Permission::Checking,
        delivery_failed: false,
        generation: 0,
        seen: BTreeMap::new(),
    };
    state.check(false);
    cx.set_global(state);
    cx.observe_global::<Changed>(|cx| {
        cx.update_global::<Notifications, _>(|state, cx| state.sync(cx));
    })
    .detach();
    cx.on_app_quit(|cx| {
        cx.global_mut::<Notifications>().clear();
        async {}
    })
    .detach();
}

fn handle(event: Event, cx: &mut App) {
    let state = cx.global_mut::<Notifications>();
    match event {
        Event::Permission(generation, permission) => {
            if generation == state.generation && state.enabled {
                state.permission = permission;
                if permission == Permission::Blocked {
                    state.clear();
                }
                cx.set_global(Changed);
            }
        }
        Event::Posted(id, success) => {
            if state.find(&id).is_none() {
                // An approval can disappear while macOS is scheduling it.
                state.backend.remove(&id);
            } else {
                // A single scheduling error must not disable future alerts.
                state.delivery_failed = !success;
                cx.set_global(Changed);
            }
        }
        Event::Open(id) => {
            let Some(key) = state.find(&id) else { return };
            if queue(cx).is_some_and(|q| q.pending.contains(&key)) {
                review(key, cx);
                cx.activate(true);
                cx.dispatch_action(&crate::menus::ShowMain);
            }
        }
    }
}

pub(crate) fn refresh(cx: &mut App) {
    if cx
        .try_global::<Notifications>()
        .is_some_and(|s| s.enabled && s.permission != Permission::Checking)
    {
        cx.global_mut::<Notifications>().check(false);
    }
}

pub(crate) fn toggle(enabled: bool, cx: &mut App) {
    let state = cx.global_mut::<Notifications>();
    state.backend.save(enabled);
    state.enabled = enabled;
    state.delivery_failed = false;
    if !enabled {
        state.clear();
    }
    state.check(enabled);
    cx.set_global(Changed);
}

pub(crate) fn setting(cx: &App) -> Option<(bool, &'static str)> {
    let state = cx.try_global::<Notifications>()?;
    let note = match (state.enabled, state.permission) {
        (true, Permission::Checking) => "Checking macOS notification permission…",
        (true, Permission::Blocked) => "Allow alerts in System Settings → Notifications → Terust.",
        (true, Permission::Failed) => {
            "Could not enable notifications. Turn this off and on to retry."
        }
        (true, Permission::Ready) if state.delivery_failed => {
            "macOS could not deliver the last alert. Check Notifications in System Settings."
        }
        _ => "Background alerts show the agent, operation and task name.",
    };
    Some((state.enabled, note))
}
