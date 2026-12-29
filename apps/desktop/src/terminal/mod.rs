mod canvas;
mod challenge;
mod completion;
mod input;
mod logging;
pub(crate) mod network;
mod prompt;
mod serial;
#[cfg(test)]
mod tests;
pub(crate) mod themes;

use crate::preferences;
use crate::theme::palette;
use crate::ui::*;
use canvas::{DEFAULT_CELL_HEIGHT, DEFAULT_CELL_WIDTH};
use challenge::ChallengeInputs;
use gpui::{prelude::*, *};
use gpui_component::input::{InputEvent, InputState};
use prompt::PromptField;
use std::{collections::VecDeque, ops::Range, time::Duration};
use terust_model::{BackspaceMode, SshTarget, TerminalSettings};
use terust_session::{
    AuthPrompt, Command, Event, ExitReason, INITIAL_SIZE, SecretKind, Session, TrustDecision,
};
use terust_terminal::{Find, Screen};
use themes::TerminalTheme;
use zeroize::Zeroizing;

const OUTPUT_EVENTS_PER_FRAME: usize = 32;
const OUTPUT_BYTES_PER_FRAME: usize = 256 * 1024;
const RESIZE_IDLE: Duration = Duration::from_millis(300);
const INPUT_BUSY: &str =
    "Input was not sent. Wait for the terminal or try a smaller paste (up to 8 MiB).";

#[derive(Clone, Copy)]
pub(crate) enum SessionKind {
    #[cfg_attr(not(feature = "plugins"), allow(dead_code))]
    Command,
    Local,
    Serial,
    Ssh,
    Telnet,
    Mosh,
}
impl SessionKind {
    fn label(self) -> &'static str {
        match self {
            Self::Local => "Local",
            Self::Command => "SSH command",
            Self::Serial => "Serial",
            Self::Ssh => "SSH",
            Self::Telnet => "Telnet",
            Self::Mosh => "Mosh",
        }
    }
}
enum State {
    Connecting,
    Active,
    Closed(ExitReason),
}
pub(crate) enum SessionAction {
    Connected,
    NetworkChanged,
    UbuntuGreeting,
    Close,
    Ended,
    EditHost,
    Restart { automatic: bool },
    SavePassword(Zeroizing<String>),
}

impl EventEmitter<SessionAction> for Terminal {}

pub struct Terminal {
    session: Session,
    network: network::Connection,
    serial: Option<serial::Form>,
    screen: Screen,
    compact_task: Option<Task<()>>,
    pub(crate) search: Entity<InputState>,
    focus: FocusHandle,
    accept_prompt: FocusHandle,
    cancel_prompt: FocusHandle,
    save_prompt: FocusHandle,
    prompt: Option<AuthPrompt>,
    connection_stage: usize,
    challenge: Option<ChallengeInputs>,
    password: PromptField,
    can_edit_host: bool,
    can_save_password: bool,
    jump_host: Option<String>,
    edited_target: Option<SshTarget>,
    password_save_error: Option<String>,
    input_notice: Option<&'static str>,
    paste_notice_timer: Option<Task<()>>,
    last_password: Option<Zeroizing<String>>,
    save_password: bool,
    password_options: bool,
    show_logs: bool,
    log_scroll: ScrollHandle,
    log: VecDeque<String>,
    activity: logging::Activity,
    kind: SessionKind,
    state: State,
    was_active: bool,
    greeting: (usize, usize),
    title: String,
    endpoint: String,
    file_destination: Option<String>,
    forwarding: bool,
    session_size: Option<(u16, u16)>,
    bounds: Bounds<Pixels>,
    cell_width: f32,
    cell_height: f32,
    settings: TerminalSettings,
    theme_override: Option<String>,
    resolved_font: String,
    font_size_override: Option<u16>,
    marked: String,
    marked_selection: Range<usize>,
    backspace: BackspaceMode,
    scroll_remainder: f32,
}

impl Terminal {
    #[cfg(test)]
    pub(crate) fn contains_text(&self, text: &str) -> bool {
        self.screen
            .cells()
            .map(|c| c.glyph)
            .collect::<String>()
            .contains(text)
    }

    #[cfg(test)]
    pub(crate) fn has_visible_output(&self) -> bool {
        self.screen
            .cells()
            .any(|cell| !cell.hidden && !cell.glyph.is_whitespace())
    }

    pub fn new(
        session: Session,
        endpoint: String,
        kind: SessionKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let screen = Screen::new(INITIAL_SIZE.0, INITIAL_SIZE.1);
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search terminal")
                .validate(|text, _| !text.contains(['\n', '\r']))
        });
        cx.subscribe(&search, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Change => this.find(Find::Newest, cx),
            InputEvent::PressEnter { .. } => this.find(Find::Previous, cx),
            _ => {}
        })
        .detach();
        let password = cx.new(|cx| InputState::new(window, cx).masked(true));
        cx.subscribe_in(&password, window, |this, _, ev, w, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.answer(TrustDecision::Once, w, cx);
            }
        })
        .detach();
        let rx = session.events().clone();
        cx.spawn_in(window, async move |view, cx| {
            while let Ok(first) = rx.recv().await {
                let mut remaining = OUTPUT_BYTES_PER_FRAME;
                let batch = std::iter::once(first)
                    .chain(std::iter::from_fn(|| rx.try_recv().ok()))
                    .take(OUTPUT_EVENTS_PER_FRAME);
                if view
                    .update_in(cx, |t, w, cx| {
                        for output in batch {
                            if let Event::Data(bytes) = &output {
                                remaining = remaining.saturating_sub(bytes.len());
                            }
                            t.receive(output, w, cx);
                            if remaining == 0 {
                                break;
                            }
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(8))
                    .await;
            }
        })
        .detach();
        let settings = TerminalSettings::default();
        let resolved_font = themes::resolve_font_family(&settings.font_family, cx);
        let is_local = matches!(kind, SessionKind::Local);
        let mut terminal = Self {
            session,
            network: Default::default(),
            serial: None,
            screen,
            compact_task: None,
            search,
            focus: cx.focus_handle(),
            accept_prompt: cx.focus_handle().tab_stop(true),
            cancel_prompt: cx.focus_handle().tab_stop(true),
            save_prompt: cx.focus_handle().tab_stop(true),
            prompt: None,
            connection_stage: 0,
            challenge: None,
            password: PromptField::new(password),
            can_edit_host: false,
            can_save_password: false,
            jump_host: None,
            edited_target: None,
            password_save_error: None,
            input_notice: None,
            paste_notice_timer: None,
            last_password: None,
            save_password: false,
            password_options: false,
            show_logs: false,
            log_scroll: ScrollHandle::new(),
            log: VecDeque::from([format!("Connecting to {endpoint}")]),
            activity: Default::default(),
            state: if is_local {
                State::Active
            } else {
                State::Connecting
            },
            was_active: is_local,
            greeting: (0, 0),
            title: endpoint.clone(),
            kind,
            endpoint,
            file_destination: None,
            forwarding: false,
            session_size: None,
            bounds: Bounds::default(),
            cell_width: DEFAULT_CELL_WIDTH,
            cell_height: DEFAULT_CELL_HEIGHT,
            settings,
            theme_override: None,
            resolved_font,
            font_size_override: None,
            marked: String::new(),
            marked_selection: 0..0,
            backspace: BackspaceMode::Default,
            scroll_remainder: 0.,
        };
        terminal.install_logging(cx);
        terminal
    }

    pub(crate) fn set_title(&mut self, title: String) {
        self.title = title;
    }

    pub(crate) fn set_theme_override(&mut self, theme: Option<String>, cx: &mut Context<Self>) {
        self.theme_override = theme.filter(|name| !name.trim().is_empty());
        cx.notify();
    }

    pub(crate) fn apply_settings(&mut self, settings: &TerminalSettings, cx: &mut Context<Self>) {
        let font_changed = self.settings.font_family != settings.font_family;
        let size_changed = self.settings.font_size != settings.font_size;
        self.settings = settings.clone().normalized();
        if font_changed {
            self.resolved_font = themes::resolve_font_family(&self.settings.font_family, cx);
        }
        if size_changed {
            self.font_size_override = None;
        }
        cx.notify();
    }

    pub(crate) fn active_theme(&self) -> &'static TerminalTheme {
        let name = self
            .theme_override
            .as_deref()
            .unwrap_or(self.settings.theme.as_str());
        themes::lookup(name)
    }

    pub(crate) fn effective_font_size(&self) -> u16 {
        self.font_size_override.unwrap_or(self.settings.font_size)
    }

    pub(crate) fn adjust_font_size(&mut self, delta: i16, cx: &mut Context<Self>) {
        let current = i16::try_from(self.effective_font_size()).unwrap_or(14);
        let next = current.saturating_add(delta).clamp(
            i16::try_from(TerminalSettings::MIN_FONT_SIZE).unwrap_or(4),
            i16::try_from(TerminalSettings::MAX_FONT_SIZE).unwrap_or(40),
        ) as u16;
        self.font_size_override = Some(next);
        cx.notify();
    }

    pub(crate) fn reset_font_size(&mut self, cx: &mut Context<Self>) {
        self.font_size_override = None;
        cx.notify();
    }

    pub(crate) fn find(&mut self, step: Find, cx: &mut Context<Self>) {
        self.screen.find(&self.search.read(cx).value(), step);
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn selection(&self) -> Option<String> {
        self.screen.selection()
    }

    pub(crate) fn has_live_session(&self) -> bool {
        !matches!(self.state, State::Closed(_))
    }

    pub(crate) fn is_active(&self) -> bool {
        matches!(self.state, State::Active) && self.prompt.is_none() && self.network.ready()
    }

    fn schedule_compaction(&mut self, cx: &mut Context<Self>) {
        if self.compact_task.is_some() || !self.screen.needs_compaction() {
            return;
        }
        let executor = cx.background_executor().clone();
        self.compact_task = Some(cx.spawn(async move |weak, cx| {
            executor.timer(RESIZE_IDLE).await;
            while weak
                .update(cx, |terminal, _| {
                    let more = terminal.screen.compact_scrollback();
                    if !more {
                        terminal.compact_task = None;
                    }
                    more
                })
                .unwrap_or(false)
            {
                // The grid belongs to the UI thread. Yield between batches
                // without repainting or sending another resize to the PTY.
                executor.timer(Duration::from_millis(8)).await;
            }
        }));
    }

    fn receive(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            Event::Data(bytes) => {
                // Recognize the login greeting even across SSH packets. Never
                // send a probe, buffer output, or inspect the rest of a session.
                if self.was_active
                    && matches!(self.kind, SessionKind::Ssh)
                    && self.greeting.0 < 4096
                {
                    const PREFIX: &[u8] = b"Welcome to Ubuntu ";
                    let (seen, matched) = &mut self.greeting;
                    for &b in bytes.iter().take(4096 - *seen) {
                        *seen += 1;
                        *matched = if b == PREFIX[*matched] {
                            *matched + 1
                        } else {
                            usize::from(b == PREFIX[0])
                        };
                        if *matched == PREFIX.len() {
                            *seen = 4096;
                            cx.emit(SessionAction::UbuntuGreeting);
                            break;
                        }
                    }
                }
                self.log_output(&bytes, cx);
                let reply = self.screen.feed(&bytes);
                // A full-screen application may just have restored scrollback.
                self.schedule_compaction(cx);
                if self.screen.take_bell() && preferences::get(cx).bell {
                    #[cfg(target_os = "macos")]
                    objc2_app_kit::NSBeep();
                }
                if !reply.is_empty() && self.session.send(Command::Write(reply)).is_err() {
                    self.input_notice = Some(INPUT_BUSY);
                }
            }
            Event::Connected => {
                self.connection_stage = 3;
                self.start_log(cx);
                self.state = State::Active;
                self.was_active = true;
                cx.emit(SessionAction::Connected);
                self.record_log(
                    if matches!(self.kind, SessionKind::Mosh) {
                        "Mosh client started"
                    } else if matches!(self.kind, SessionKind::Telnet) {
                        "Telnet session opened"
                    } else if matches!(self.kind, SessionKind::Serial) {
                        "Serial connection opened"
                    } else {
                        "SSH session opened"
                    }
                    .into(),
                );
                if let Some(password) = self.last_password.take()
                    && std::mem::take(&mut self.save_password)
                {
                    cx.emit(SessionAction::SavePassword(password));
                }
            }
            Event::Finished(exit) => {
                self.input_notice = None;
                self.finish_log(
                    match exit {
                        ExitReason::Failed(_) => "Failed",
                        ExitReason::Disconnected | ExitReason::TimedOut => "Disconnected",
                        _ => "Closed",
                    },
                    cx,
                );
                let interrupted = matches!(self.state, State::Active)
                    && matches!(exit, ExitReason::Disconnected | ExitReason::TimedOut);
                self.state = State::Closed(exit);
                self.record_log(self.status());
                self.log_scroll.set_offset(Point::default());
                self.prompt = None;
                self.challenge = None;
                if self.focus.contains_focused(window, cx) {
                    self.focus.focus(window);
                }
                let retry = interrupted
                    && matches!(self.kind, SessionKind::Ssh)
                    && preferences::get(cx).reconnect;
                self.network.finished(retry, cx);
                match self.kind {
                    SessionKind::Local => cx.emit(SessionAction::Close),
                    SessionKind::Command
                        if matches!(self.state, State::Closed(ExitReason::Exited(0))) =>
                    {
                        cx.emit(SessionAction::Close)
                    }
                    SessionKind::Command => cx.emit(SessionAction::Ended),
                    SessionKind::Serial => {
                        if let Some(form) = &mut self.serial {
                            form.connecting = false;
                        }
                        cx.emit(SessionAction::Ended);
                    }
                    SessionKind::Ssh if retry && self.network.ready() => {
                        cx.emit(SessionAction::Restart { automatic: true });
                    }
                    SessionKind::Ssh | SessionKind::Telnet | SessionKind::Mosh => {
                        cx.emit(SessionAction::Ended)
                    }
                }
            }
            Event::JumpHost(host) => {
                self.connection_stage = 0;
                self.record_log(match &host {
                    Some(jump) => format!("Connecting to jump host {jump}"),
                    None => format!("Continuing to {}", self.endpoint),
                });
                self.jump_host = host;
            }
            Event::Prompt(prompt) => {
                // Keep the last observed step when the prompt is dismissed or login fails.
                self.connection_stage = match &prompt {
                    AuthPrompt::Username(_) => 0,
                    AuthPrompt::Trust(..) => 1,
                    AuthPrompt::Secret(..) | AuthPrompt::Challenge(..) => 2,
                };
                self.password_options = false;
                self.show_logs = false;
                self.record_log(
                    match &prompt {
                        AuthPrompt::Username(_) => "Waiting for SSH username",
                        AuthPrompt::Trust(details, _) if details.previous_fingerprint.is_some() => {
                            "SSH host key changed. Waiting for confirmation"
                        }
                        AuthPrompt::Trust(..) => "Waiting for host key confirmation",
                        AuthPrompt::Secret(SecretKind::Password, _) => {
                            "Server requested a password"
                        }
                        AuthPrompt::Secret(SecretKind::KeyPassphrase, _) => {
                            "Private key requires a passphrase"
                        }
                        AuthPrompt::Challenge(..) => {
                            "Server requested keyboard-interactive authentication"
                        }
                    }
                    .into(),
                );
                self.challenge = match &prompt {
                    AuthPrompt::Challenge(details, _) => {
                        Some(ChallengeInputs::new(details, window, cx))
                    }
                    AuthPrompt::Secret(..) | AuthPrompt::Username(_) => {
                        self.password.revealed = false;
                        self.password.input.update(cx, |p, cx| {
                            p.set_masked(matches!(prompt, AuthPrompt::Secret(..)), window, cx);
                            let prefill = match &prompt {
                                AuthPrompt::Secret(SecretKind::Password, _)
                                    if self.jump_host.is_none() =>
                                {
                                    self.last_password.as_deref().map(String::as_str)
                                }
                                _ => None,
                            };
                            p.set_value(prefill.unwrap_or_default().to_owned(), window, cx);
                        });
                        None
                    }
                    AuthPrompt::Trust(..) => None,
                };
                self.prompt = Some(prompt);
                if self.focus.contains_focused(window, cx) {
                    self.take_focus(window, cx);
                }
            }
        }
    }

    fn record_log(&mut self, entry: String) {
        const LOG_LIMIT: usize = 64;
        if self.log.len() == LOG_LIMIT {
            self.log.pop_front();
        }
        self.log.push_back(entry);
    }

    fn log_text(&self) -> String {
        self.log
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn status(&self) -> String {
        match &self.state {
            State::Active => match self.kind {
                SessionKind::Local => "Local shell",
                SessionKind::Command => "Interactive command",
                SessionKind::Ssh
                | SessionKind::Telnet
                | SessionKind::Mosh
                | SessionKind::Serial => "Connected",
            }
            .into(),
            State::Connecting => "Connecting…".into(),
            State::Closed(ExitReason::Disconnected) => {
                format!("{} session closed", self.kind.label())
            }
            State::Closed(ExitReason::TimedOut) => {
                "SSH connection timed out. The server stopped responding.".into()
            }
            State::Closed(ExitReason::Failed(reason)) => reason.clone(),
            State::Closed(ExitReason::Exited(code)) => format!(
                "{} exited ({code})",
                match self.kind {
                    SessionKind::Local => "Shell",
                    SessionKind::Command => "Command",
                    SessionKind::Serial => "Serial connection",
                    SessionKind::Ssh => "SSH session",
                    SessionKind::Telnet => "Telnet session",
                    SessionKind::Mosh => "Mosh session",
                }
            ),
        }
    }

    #[cfg(feature = "plugins")]
    pub(crate) fn input_focus(&self) -> FocusHandle {
        self.focus.clone()
    }

    pub fn take_focus(&self, w: &mut Window, cx: &App) {
        match self.prompt {
            Some(AuthPrompt::Trust(..)) => self.cancel_prompt.focus(w),
            Some(AuthPrompt::Secret(..) | AuthPrompt::Username(_)) => {
                self.password.input.focus_handle(cx).focus(w)
            }
            Some(AuthPrompt::Challenge(..)) => {
                if !self
                    .challenge
                    .as_ref()
                    .is_some_and(|form| form.focus(w, cx))
                {
                    self.accept_prompt.focus(w);
                }
            }
            None => self.focus.focus(w),
        }
    }

    fn answer(&mut self, decision: TrustDecision, w: &mut Window, cx: &mut Context<Self>) {
        let accept = decision != TrustDecision::Reject;
        match self.prompt.take() {
            Some(AuthPrompt::Username(reply)) => {
                if accept {
                    let username = self.password.input.read(cx).value().trim().to_owned();
                    if self.jump_host.is_none() {
                        self.activity.username = username.clone();
                    }
                    let _ = reply.send(username);
                }
                self.password
                    .input
                    .update(cx, |p, cx| p.set_value("", w, cx));
            }
            Some(AuthPrompt::Secret(kind, reply)) => {
                if accept {
                    let value = Zeroizing::new(self.password.input.read(cx).value().to_string());
                    if self.jump_host.is_none() && kind == SecretKind::Password {
                        self.last_password = Some(value.clone());
                        self.save_password = decision == TrustDecision::Save;
                    }
                    let _ = reply.send(value);
                }
                self.password
                    .input
                    .update(cx, |p, cx| p.set_value("", w, cx));
            }
            Some(AuthPrompt::Challenge(_, reply)) => {
                if let Some(form) = self.challenge.take()
                    && accept
                {
                    let _ = reply.send(form.answers(cx));
                }
            }
            Some(AuthPrompt::Trust(_, reply)) => {
                let _ = reply.send(decision);
            }
            None => return,
        }
        self.focus.focus(w);
        cx.notify();
    }

    pub(crate) fn set_backspace(&mut self, mode: BackspaceMode) {
        self.backspace = mode;
    }

    pub(crate) fn enable_host_actions(&mut self, can_save_password: bool) {
        self.can_edit_host = true;
        self.can_save_password = can_save_password;
    }

    pub(crate) fn set_edited_target(&mut self, target: Option<SshTarget>) {
        self.edited_target = target;
    }

    pub(crate) fn edited_target(&self) -> Option<&SshTarget> {
        self.edited_target.as_ref()
    }

    pub(crate) fn report_password_save_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.password_save_error = Some(error);
        cx.notify();
    }

    pub(crate) fn inherit_history(&mut self, old: &mut Self, keep_password: bool) {
        std::mem::swap(&mut self.screen, &mut old.screen);
        self.screen.resume_session();
        self.was_active = old.was_active;
        if keep_password {
            self.last_password = old.last_password.take();
        }
    }

    fn close_prompt(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.answer(TrustDecision::Reject, w, cx);
        cx.emit(SessionAction::Close);
    }

    fn write(&mut self, bytes: Vec<u8>) {
        if self.is_active() {
            self.screen.follow_input();
            self.input_notice = self
                .session
                .send(Command::Write(bytes))
                .is_err()
                .then_some(INPUT_BUSY);
        }
    }

    pub(crate) fn report_reconnect_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.state = State::Closed(ExitReason::Failed(error));
        self.record_log(self.status());
        cx.emit(SessionAction::Ended);
        cx.notify();
    }

    pub(crate) fn uses_mosh(&self) -> bool {
        matches!(self.kind, SessionKind::Mosh)
    }

    pub(crate) fn can_restart(&self) -> bool {
        matches!(
            self.kind,
            SessionKind::Ssh | SessionKind::Telnet | SessionKind::Mosh
        ) && matches!(self.state, State::Closed(_))
            && self.network.ready()
    }

    pub(crate) fn start_over(&mut self, cx: &mut Context<Self>) {
        if self.can_restart() {
            cx.emit(SessionAction::Restart { automatic: false });
        }
    }

    fn should_show_connection_screen(&self) -> bool {
        if self.file_destination.is_some() {
            return true;
        }
        if !matches!(
            self.kind,
            SessionKind::Ssh | SessionKind::Telnet | SessionKind::Mosh
        ) {
            return false;
        }
        self.prompt.is_some() || (!matches!(self.state, State::Active) && !self.was_active)
    }
}

impl Render for Terminal {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(form) = &self.serial
            && !self.is_active()
        {
            return self.serial_panel(form, cx);
        }
        if self.should_show_connection_screen() {
            return self.connection_panel(cx);
        }
        let view = cx.entity();
        let theme = self.active_theme();
        let completion = self.completion(w, cx);
        let closed_after_active = self.can_restart()
            || matches!(self.kind, SessionKind::Command) && matches!(self.state, State::Closed(_));
        col()
            .size_full()
            .bg(rgb(theme.background))
            .relative()
            .key_context(if self.is_active() && self.marked.is_empty() {
                "Terminal SessionInput"
            } else {
                "Terminal"
            })
            .track_focus(&self.focus)
            .when(self.is_active(), |body| {
                body.on_action(cx.listener(|t, _: &gpui_component::input::Copy, _, cx| {
                    if let Some(s) = t.screen.selection() {
                        cx.write_to_clipboard(ClipboardItem::new_string(s));
                    }
                }))
                .on_action(
                    cx.listener(|t, _: &gpui_component::input::Paste, _, cx| t.paste_clipboard(cx)),
                )
                .on_action(cx.listener(
                    |t, _: &gpui_component::input::SelectAll, _, cx| {
                        t.screen.select_all();
                        cx.notify();
                    },
                ))
            })
            .capture_key_down(cx.listener(Self::prompt_key))
            .on_key_down(cx.listener(Self::key))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .px(px(12.))
                    .pt(px(1.))
                    .pb(px(10.))
                    .cursor_text()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|t, ev: &MouseDownEvent, w, cx| {
                            t.take_focus(w, cx);
                            let (column, row, right_half) = t.cell_at(ev.position);
                            t.screen
                                .start_selection(column, row, right_half, ev.click_count >= 2);
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|t, _, w, cx| {
                            t.take_focus(w, cx);
                            if t.settings.right_click_to_paste {
                                t.paste_clipboard(cx);
                            }
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|t, _, _, cx| {
                            if t.settings.right_click_to_paste
                                && let Some(text) = t.screen.selection().filter(|s| !s.is_empty())
                            {
                                cx.write_to_clipboard(ClipboardItem::new_string(text));
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|t, ev: &MouseMoveEvent, _, cx| {
                        if ev.dragging() {
                            let (column, row, right_half) = t.cell_at(ev.position);
                            t.screen.extend_selection(column, row, right_half);
                            cx.notify();
                        }
                    }))
                    .on_scroll_wheel(cx.listener(Self::wheel))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, (), w, cx| {
                                view.update(cx, |t, cx| t.paint(bounds, w, cx))
                            },
                        )
                        .size_full(),
                    ),
            )
            .when_some(completion, |body, suggestion| body.child(suggestion))
            .when_some(self.network_message(), |body, message| {
                body.child(
                    row()
                        .debug_selector(|| "ssh-network-status".into())
                        .flex_none()
                        .bg(rgb(palette().surface))
                        .px_4()
                        .py_2()
                        .child(caption(message.to_owned())),
                )
            })
            .when(closed_after_active, |body| {
                body.child(
                    row()
                        .flex_shrink_0()
                        .border_t_1()
                        .border_color(rgb(palette().edge))
                        .bg(rgb(palette().surface))
                        .px_4()
                        .py_2()
                        .gap_2()
                        .child(caption(self.status()))
                        .child(div().flex_1())
                        .child(session_button(
                            "close-failure",
                            "Close",
                            false,
                            || SessionAction::Close,
                            cx,
                        ))
                        .when(self.can_edit_host, |bar| {
                            bar.child(session_button(
                                "edit-host",
                                "Edit host",
                                false,
                                || SessionAction::EditHost,
                                cx,
                            ))
                        })
                        .child(
                            button("copy-logs", "Copy logs", false).on_click(cx.listener(
                                |t, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(t.log_text()));
                                },
                            )),
                        )
                        .when(self.can_restart(), |bar| {
                            bar.child(session_button(
                                "reconnect",
                                "Start over",
                                true,
                                || SessionAction::Restart { automatic: false },
                                cx,
                            ))
                        }),
                )
            })
            .when_some(self.input_notice, |body, message| {
                // A rejected paste must not resize the PTY or redraw a full-screen program.
                let cursor_near_top = self.screen.cursor().1 < 3;
                body.child(
                    caption(message)
                        .debug_selector(|| "terminal-input-notice".into())
                        .absolute()
                        .left_2()
                        .right_2()
                        .when(cursor_near_top, |bar| bar.bottom_2())
                        .when(!cursor_near_top, |bar| bar.top_2())
                        .rounded_md()
                        .px_3()
                        .py_2()
                        .bg(rgb(palette().warning_bg))
                        .text_color(rgb(palette().warning)),
                )
            })
            .when_some(self.password_save_error.as_ref(), |body, error| {
                body.child(
                    row()
                        .flex_shrink_0()
                        .border_t_1()
                        .border_color(rgb(palette().edge))
                        .bg(rgb(palette().surface))
                        .px_4()
                        .py_1()
                        .justify_between()
                        .child(caption(format!("Could not save the password. {error}")))
                        .child(
                            div()
                                .id("dismiss-password-error")
                                .px_2()
                                .cursor_pointer()
                                .text_color(rgb(palette().muted))
                                .hover(|s| s.text_color(rgb(palette().ink)))
                                .child("×")
                                .on_click(cx.listener(|t, _, _, cx| {
                                    t.password_save_error = None;
                                    cx.notify();
                                })),
                        ),
                )
            })
    }
}

pub(super) fn session_button(
    id: &'static str,
    label: &'static str,
    primary: bool,
    action: fn() -> SessionAction,
    cx: &Context<Terminal>,
) -> Stateful<Div> {
    button(id, label, primary)
        .focusable()
        .tab_stop(true)
        .focus(|s| s.border_color(rgb(palette().ink)))
        .on_click(cx.listener(move |_, _, _, cx| cx.emit(action())))
        .on_key_down(cx.listener(move |_, event: &KeyDownEvent, w, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                w.prevent_default();
                cx.stop_propagation();
                cx.emit(action());
            }
        }))
}
