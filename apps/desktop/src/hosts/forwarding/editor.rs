use super::*;
use gpui_component::input::InputEvent;
use std::{net::SocketAddr, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Local,
    Remote,
    Dynamic,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Form,
    Type,
    Port,
    Host,
    Destination,
    Label,
}

impl Kind {
    pub(super) fn of(target: &ForwardTarget) -> Self {
        match target {
            ForwardTarget::Local(_) => Self::Local,
            ForwardTarget::Remote(_) => Self::Remote,
            ForwardTarget::Dynamic => Self::Dynamic,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Local => "Local",
            Self::Remote => "Remote",
            Self::Dynamic => "Dynamic",
        }
    }

    pub(super) fn steps(self) -> &'static [Step] {
        use Step::*;
        match self {
            Self::Local => &[Type, Port, Host, Destination, Label],
            Self::Remote => &[Type, Host, Port, Destination, Label],
            Self::Dynamic => &[Type, Port, Host, Label],
        }
    }
}

pub(super) struct Draft {
    pub id: Option<i64>,
    // Autosave assigns an id without leaving the New Port Forwarding form.
    pub creating: bool,
    pub kind: Kind,
    pub step: Step,
    pub label: Entity<InputState>,
    pub port: Entity<InputState>,
    pub bind: Entity<InputState>,
    pub host: Option<HostId>,
    pub destination: Entity<InputState>,
    pub destination_port: Entity<InputState>,
    pub dirty: bool,
    saving: Option<Task<()>>,
}

fn port_input(
    value: Option<u16>,
    w: &mut Window,
    cx: &mut Context<ForwardingPage>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(w, cx)
            .default_value(value.map(|p| p.to_string()).unwrap_or_default())
            .validate(|s, _| {
                s.is_empty() || (s.bytes().all(|b| b.is_ascii_digit()) && s.parse::<u16>().is_ok())
            })
    })
}

impl Draft {
    pub(super) fn bind_address(&self, cx: &App) -> Result<SocketAddr> {
        let port = self.port.read(cx).value().parse::<u16>()?;
        anyhow::ensure!(port != 0, "Enter a port from 1 to 65535.");
        let ip = self.bind.read(cx).value();
        let address = match ip.trim() {
            "" | "localhost" => std::net::Ipv4Addr::LOCALHOST.into(),
            s => s.parse().context("Enter a bind IP address.")?,
        };
        Ok(SocketAddr::new(address, port))
    }

    fn target(&self, cx: &App) -> Result<ForwardTarget> {
        if self.kind == Kind::Dynamic {
            return Ok(ForwardTarget::Dynamic);
        }
        let endpoint = Endpoint {
            address: self.destination.read(cx).value().trim().to_owned(),
            port: self.destination_port.read(cx).value().parse()?,
        };
        let target = if self.kind == Kind::Remote {
            ForwardTarget::Remote(endpoint)
        } else {
            ForwardTarget::Local(endpoint)
        };
        target.validate()?;
        Ok(target)
    }

    pub(super) fn profile(&self, cx: &App) -> Result<ForwardProfile> {
        let profile = ForwardProfile {
            label: self.label.read(cx).value().trim().to_owned(),
            host: self.host,
            bind: self.bind_address(cx)?,
            target: self.target(cx)?,
        };
        profile.validate()?;
        Ok(profile)
    }

    pub(super) fn can_advance(&self, cx: &App) -> bool {
        match self.step {
            Step::Form => false,
            Step::Type => true,
            Step::Host => self.host.is_some(),
            Step::Port => self.bind_address(cx).is_ok(),
            Step::Destination => self.target(cx).is_ok(),
            Step::Label => self.profile(cx).is_ok(),
        }
    }
}

impl ForwardingPage {
    pub(super) fn restore_focus(&self, w: &mut Window, cx: &App) {
        if let Some(picker) = &self.picker {
            picker.search.focus_handle(cx).focus(w);
        } else if let Some((_, login, _)) = &self.login {
            login.read(cx).take_focus(w, cx);
        } else if let Some((.., input)) = &self.username {
            input.focus_handle(cx).focus(w);
        } else if let Some(draft) = &self.draft {
            match draft.step {
                Step::Type | Step::Host => self.next.focus(w),
                Step::Form | Step::Label => draft.label.focus_handle(cx).focus(w),
                Step::Port => draft.port.focus_handle(cx).focus(w),
                Step::Destination => draft.destination.focus_handle(cx).focus(w),
            }
        } else {
            self.focus.focus(w);
        }
    }

    pub(super) fn edit(
        &mut self,
        id: Option<i64>,
        kind: Kind,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.finish(w, cx) {
            return;
        }
        let profile = id
            .and_then(|id| self.rules.iter().find(|r| r.id == id))
            .map(|r| &r.profile);
        if id.is_some() && profile.is_none() {
            return;
        }
        let destination = profile.and_then(|p| p.target.destination());
        let draft = Draft {
            id,
            creating: id.is_none(),
            kind: profile.map_or(kind, |p| Kind::of(&p.target)),
            step: Step::Form,
            label: field(profile.map_or("", |p| &p.label), "", w, cx),
            bind: field(
                &profile.map(|p| p.bind.ip().to_string()).unwrap_or_default(),
                "",
                w,
                cx,
            ),
            port: port_input(profile.map(|p| p.bind.port()), w, cx),
            host: profile.and_then(|p| p.host),
            destination: field(destination.map_or("", |dst| &dst.address), "", w, cx),
            destination_port: port_input(destination.map(|dst| dst.port), w, cx),
            dirty: false,
            saving: None,
        };
        for input in [
            &draft.label,
            &draft.bind,
            &draft.port,
            &draft.destination,
            &draft.destination_port,
        ] {
            let marker = draft.label.downgrade();
            cx.subscribe(input, move |page, _, event: &InputEvent, cx| {
                if !page
                    .draft
                    .as_ref()
                    .is_some_and(|d| Some(&d.label) == marker.upgrade().as_ref())
                {
                    return;
                }
                if matches!(event, InputEvent::Change) {
                    page.changed(cx)
                } else {
                    cx.notify()
                }
            })
            .detach();
        }
        self.draft = Some(draft);
        self.selected = id;
        self.error = None;
        self.restore_focus(w, cx);
        cx.notify();
    }

    pub(super) fn changed(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = &mut self.draft else { return };
        self.error = None;
        draft.dirty = true;
        draft.saving = None;
        if draft.step == Step::Form && draft.profile(cx).is_ok() {
            let timer = cx.background_executor().timer(Duration::from_millis(500));
            draft.saving = Some(cx.spawn(async move |page, cx| {
                timer.await;
                let _ = page.update(cx, |page, cx| {
                    page.save(cx);
                });
            }));
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(draft) = &mut self.draft else {
            return true;
        };
        let Ok(profile) = draft.profile(cx) else {
            return false;
        };
        match self.vault.save_forward(draft.id, &profile) {
            Ok(id) => {
                if draft.step == Step::Label {
                    draft.creating = false;
                }
                draft.dirty = false;
                draft.id = Some(id);
                draft.step = Step::Form;
                self.selected = Some(id);
                self.error = None;
                self.load(cx);
                true
            }
            Err(error) => {
                self.error = Some(error.to_string());
                cx.notify();
                false
            }
        }
    }

    pub(super) fn finish(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(draft) = &self.draft
            && draft.dirty
            && draft.step == Step::Form
        {
            if draft.profile(cx).is_err() {
                cx.emit(ForwardAction::Confirm(None));
                return false;
            }
            if !self.save(cx) {
                return false;
            }
        }
        self.draft = None;
        self.picker = None;
        self.focus.focus(w);
        cx.notify();
        true
    }

    pub(super) fn step(&mut self, step: Step, w: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &mut self.draft else { return };
        d.saving = None;
        d.step = step;
        self.wizard = step != Step::Form;
        d.bind.update(cx, |input, cx| {
            input.set_placeholder(if step == Step::Port { "0.0.0.0" } else { "" }, w, cx)
        });
        if step == Step::Port && d.kind == Kind::Remote && d.bind.read(cx).value().is_empty() {
            d.bind
                .update(cx, |input, cx| input.set_value("127.0.0.1", w, cx));
        }
        if step == Step::Form {
            if d.label.read(cx).value().is_empty() {
                d.label.update(cx, |input, cx| {
                    input.set_value(format!("{} Rule", d.kind.name()), w, cx)
                });
            }
            if d.bind.read(cx).value().is_empty() {
                d.bind
                    .update(cx, |input, cx| input.set_value("127.0.0.1", w, cx));
            }
            self.changed(cx);
        }
        self.restore_focus(w, cx);
        cx.notify();
    }

    pub(super) fn advance(&mut self, back: bool, w: &mut Window, cx: &mut Context<Self>) {
        let Some(d) = &self.draft else { return };
        if !back && !d.can_advance(cx) {
            return;
        }
        let steps = d.kind.steps();
        let Some(index) = steps.iter().position(|step| *step == d.step) else {
            return;
        };
        if back {
            self.step(steps[index.saturating_sub(1)], w, cx);
        } else if let Some(step) = steps.get(index + 1) {
            self.step(*step, w, cx);
        } else if self.save(cx) {
            self.restore_focus(w, cx);
        }
    }

    pub(super) fn choose_host(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let search = field("", "Search", w, cx);
        cx.subscribe(&search, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        self.load(cx);
        self.picker = match picker::Picker::new(search, &self.vault) {
            Ok(picker) => Some(picker),
            Err(error) => {
                self.error = Some(error.to_string());
                None
            }
        };
        self.restore_focus(w, cx);
        cx.notify();
    }

    pub(super) fn set_host(
        &mut self,
        host: Option<HostId>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.picker = None;
        let Some(d) = &mut self.draft else { return };
        d.host = host;
        let advance = d.step == Step::Host && host.is_some();
        self.changed(cx);
        if advance {
            self.advance(false, w, cx)
        } else {
            self.restore_focus(w, cx)
        }
    }
}
