//! Standalone SDK example. No native entry point or SSH command permission.
use terust_plugin_sdk::{
    Message, Plugin,
    components::{DARK, LIGHT},
    host::{Op, Reply, Request},
    ui::*,
};

#[derive(Default)]
pub struct Info {
    endpoint: String,
    username: String,
    opens: u64,
    dark: bool,
    status: String,
}

impl Plugin for Info {
    type Action = ();
    fn update(&mut self, input: Message<()>) -> Vec<Request> {
        match input {
            Message::Open(_) => {
                return vec![
                    Request::new(1, Op::Session),
                    Request::new(2, Op::Theme),
                    Request::new(3, Op::Get("opens".into())),
                ];
            }
            Message::Reply(1, Ok(Reply::Session { username, endpoint })) => {
                self.endpoint = endpoint;
                self.username = username;
            }
            Message::Reply(2, Ok(Reply::Theme { dark })) | Message::ThemeChanged { dark } => {
                self.dark = dark
            }
            Message::Reply(3, Ok(Reply::Value(v))) => {
                self.opens = v
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0)
                    .saturating_add(1);
                return vec![Request::new(
                    4,
                    Op::Put("opens".into(), self.opens.to_string()),
                )];
            }
            Message::Input((), Event::Press(..)) if !self.endpoint.is_empty() => {
                return vec![
                    Request::cancel(6),
                    Request::new(5, Op::ClipboardWrite(self.endpoint.clone())),
                ];
            }
            Message::Reply(5, Ok(Reply::Done)) => {
                self.status = "Copied".into();
                return vec![Request::after(6, 1800)];
            }
            Message::Reply(6, _) => self.status.clear(),
            Message::Reply(_, Err(e)) => self.status = e,
            _ => {}
        }
        vec![]
    }
    fn view(&self, _: Size) -> Node<()> {
        let t = if self.dark { DARK } else { LIGHT };
        col([t
            .card([
                t.caption("CURRENT SSH SESSION"),
                text(&self.endpoint).font(24.).bold(),
                text(format!("Signed in as {}", self.username)),
                t.divider(),
                row([
                    text("Copy endpoint")
                        .pad(12., 7.)
                        .bg(t.control)
                        .hover(t.hover)
                        .radius(6.)
                        .click(()),
                    t.caption(&self.status),
                ])
                .gap(12.),
                t.caption(format!("Plugin opens · {}", self.opens)),
            ])
            .width(460.)])
        .center()
        .bg(t.canvas)
        .flex()
    }
}
terust_plugin_sdk::export_plugin!(Info);
