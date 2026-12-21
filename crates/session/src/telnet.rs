//! Interactive Telnet. Only an explicit Telnet request may use these credentials.
use crate::{Backend, Command, Event, ExitReason, INITIAL_SIZE, Session, codec::Charset};
use anyhow::{Context, Result, ensure};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    runtime::Handle,
};
use zeroize::Zeroizing;

pub struct Config {
    pub address: String,
    pub port: u16,
    pub username: String,
    pub password: Option<Zeroizing<String>>,
    pub encoding: String,
    pub term: &'static str,
}

pub fn open(executor: &Handle, config: Config) -> Session {
    let (session, backend) = crate::channel();
    executor.spawn(async move {
        let exit = tokio::select! {
            biased;
            _ = backend.events.closed() => return,
            result = run(config, &backend) => match result {
                Ok(()) => ExitReason::Disconnected,
                Err(e) => ExitReason::Failed(format!("{e:#}")),
            }
        };
        let _ = backend.events.send(Event::Finished(exit)).await;
    });
    session
}

const IAC: u8 = 255;
const DONT: u8 = 254;
const DO: u8 = 253;
const WONT: u8 = 252;
const WILL: u8 = 251;
const SB: u8 = 250;
const SE: u8 = 240;
const ECHO: u8 = 1;
const SGA: u8 = 3;
const TTYPE: u8 = 24;
const NAWS: u8 = 31;

#[derive(Default)]
enum State {
    #[default]
    Data,
    Command,
    Option(u8),
    Sub,
    SubCommand,
}

#[derive(Default)]
struct Protocol {
    state: State,
    local: u32,
    remote: u32,
    sub: Vec<u8>,
    size: (u16, u16),
    cr: bool,
}

fn escaped(dst: &mut Vec<u8>, data: &[u8]) {
    for &b in data {
        dst.push(b);
        if b == IAC {
            dst.push(IAC);
        }
    }
}

impl Protocol {
    fn resize(&self, reply: &mut Vec<u8>) {
        if self.local & (1 << NAWS) != 0 {
            reply.extend([IAC, SB, NAWS]);
            escaped(reply, &self.size.0.to_be_bytes());
            escaped(reply, &self.size.1.to_be_bytes());
            reply.extend([IAC, SE]);
        }
    }

    fn negotiate(&mut self, verb: u8, option: u8, reply: &mut Vec<u8>) {
        let (flags, allowed, yes, no) = match verb {
            DO | DONT => (
                &mut self.local,
                matches!(option, SGA | TTYPE | NAWS),
                WILL,
                WONT,
            ),
            _ => (&mut self.remote, matches!(option, SGA | ECHO), DO, DONT),
        };
        let bit = 1u32.checked_shl(option.into()).unwrap_or_default();
        let enabled = *flags & bit != 0;
        if matches!(verb, DO | WILL) && !enabled {
            reply.extend([IAC, if allowed { yes } else { no }, option]);
            if allowed {
                *flags |= bit;
                if verb == DO && option == NAWS {
                    self.resize(reply);
                }
            }
        } else if matches!(verb, DONT | WONT) && enabled {
            *flags &= !bit;
            reply.extend([IAC, no, option]);
        }
    }

    fn receive(&mut self, data: &[u8], term: &str, reply: &mut Vec<u8>) -> Result<Vec<u8>> {
        let mut text = Vec::with_capacity(data.len());
        for &b in data {
            self.state = match self.state {
                State::Data if b == IAC => State::Command,
                State::Data => {
                    if !(self.cr && b == 0) {
                        text.push(b);
                    }
                    self.cr = b == b'\r';
                    State::Data
                }
                State::Command => match b {
                    IAC => {
                        text.push(IAC);
                        self.cr = false;
                        State::Data
                    }
                    DO | DONT | WILL | WONT => State::Option(b),
                    SB => {
                        self.sub.clear();
                        State::Sub
                    }
                    _ => State::Data,
                },
                State::Option(verb) => {
                    self.negotiate(verb, b, reply);
                    State::Data
                }
                State::Sub if b == IAC => State::SubCommand,
                State::SubCommand if b == SE => {
                    if self.sub == [TTYPE, 1] && self.local & (1 << TTYPE) != 0 {
                        reply.extend([IAC, SB, TTYPE, 0]);
                        escaped(reply, term.as_bytes());
                        reply.extend([IAC, SE]);
                    }
                    State::Data
                }
                State::Sub | State::SubCommand => {
                    ensure!(self.sub.len() < 4096, "Telnet subnegotiation too long");
                    self.sub.push(b);
                    State::Sub
                }
            }
        }
        Ok(text)
    }
}

fn input(bytes: &[u8], dst: &mut Vec<u8>) {
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' | b'\n' => {
                if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                dst.extend(b"\r\n");
            }
            IAC => dst.extend([IAC, IAC]),
            b => dst.push(b),
        }
        i += 1;
    }
}

#[derive(Default)]
struct Login {
    prompt: String,
    username: String,
    password: Option<Zeroizing<String>>,
}

impl Login {
    fn answer(&mut self, text: &[u8], remote_echo: bool) -> Option<Zeroizing<String>> {
        if self.username.is_empty() && self.password.is_none() {
            return None;
        }
        for &b in text {
            if matches!(b, b'\n' | b'\r') {
                self.prompt.clear();
            } else if b.is_ascii() {
                if self.prompt.len() >= 128 {
                    self.prompt.drain(..64);
                }
                self.prompt.push(b.to_ascii_lowercase() as char);
            }
        }
        let line = self.prompt.trim();
        let value = if !self.username.is_empty()
            && (matches!(line, "login:" | "username:" | "user name:")
                || line.ends_with(" login:") && !line.starts_with("last login:"))
        {
            Zeroizing::new(std::mem::take(&mut self.username))
        } else if remote_echo && line.ends_with("password:") {
            self.username.clear();
            self.password.take()?
        } else {
            return None;
        };
        self.prompt.clear();
        Some(value)
    }
}

async fn run(config: Config, backend: &Backend) -> Result<()> {
    let charset = Charset::new(&config.encoding)?;
    let mut decoder = charset.decoder();
    let mut socket = tokio::time::timeout(
        Duration::from_secs(15),
        TcpStream::connect((config.address.as_str(), config.port)),
    )
    .await
    .context("Telnet connection timed out")?
    .context("Could not reach Telnet server")?;
    socket.set_nodelay(true)?;
    let mut protocol = Protocol {
        size: INITIAL_SIZE,
        ..Default::default()
    };
    backend.events.send(Event::Connected).await?;
    let mut buf = [0u8; 8192];
    let mut login = Login {
        username: config.username,
        password: config.password,
        ..Default::default()
    };
    loop {
        let mut reply = Zeroizing::new(Vec::new());
        tokio::select! {
            result = socket.read(&mut buf) => {
                let n = result?;
                let data = protocol.receive(&buf[..n], config.term, &mut reply)?;
                let text = decoder.decode(&data, n == 0)?;
                if !text.is_empty() {
                    if let Some(value) = login.answer(&text, protocol.remote & (1 << ECHO) != 0) {
                        ensure!(!value.contains(['\r', '\n', '\0']), "Invalid Telnet credential");
                        let bytes = Zeroizing::new(charset.encode(value.as_bytes().to_vec())?);
                        escaped(&mut reply, &bytes);
                        reply.extend(b"\r\n");
                    }
                    backend.events.send(Event::Data(text)).await?;
                }
                if n == 0 {
                    return Ok(());
                }
            }
            command = backend.commands.recv() => match command? {
                Command::Resize { columns, rows } => {
                    protocol.size = (columns, rows);
                    protocol.resize(&mut reply);
                }
                Command::Write(bytes) => {
                    // Manual typing takes over from automatic login.
                    login = Login::default();
                    input(&charset.encode(bytes)?, &mut reply);
                }
            }
        }
        if !reply.is_empty() {
            socket.write_all(&reply).await?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn telnet_loopback_negotiation_login_and_encoding() -> Result<()> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let session = open(
            &Handle::current(),
            Config {
                address: "127.0.0.1".into(),
                port: listener.local_addr()?.port(),
                username: "fixture".into(),
                password: Some(String::from("private").into()),
                encoding: "GBK".into(),
                term: "xterm",
            },
        );
        tokio::time::timeout(Duration::from_secs(5), async {
            let (mut server, _) = listener.accept().await?;
            assert!(matches!(session.events().recv().await?, Event::Connected));
            server
                .write_all(&[
                    IAC, WILL, ECHO, IAC, DO, NAWS, IAC, DO, TTYPE, IAC, DO, 42, IAC, SB, TTYPE, 1,
                    IAC, SE,
                ])
                .await?;
            let mut expected = vec![
                IAC, DO, ECHO, IAC, WILL, NAWS, IAC, SB, NAWS, 0, 80, 0, 24, IAC, SE, IAC, WILL,
                TTYPE, IAC, WONT, 42, IAC, SB, TTYPE, 0,
            ];
            expected.extend(b"xterm");
            expected.extend([IAC, SE]);
            let mut response = vec![0; expected.len()];
            server.read_exact(&mut response).await?;
            assert_eq!(response, expected);
            for (message, expected) in [
                (b"login:".as_slice(), b"fixture\r\n"),
                (b"Password:", b"private\r\n"),
            ] {
                server.write_all(message).await?;
                let mut response = [0; 9];
                server.read_exact(&mut response).await?;
                assert_eq!(&response, expected);
            }
            server.write_all(&[0xd6, 0xd0]).await?;
            let mut all = Vec::new();
            while !all.ends_with("中".as_bytes()) {
                let Event::Data(data) = session.events().recv().await? else {
                    panic!("expected data")
                };
                all.extend(data);
            }
            session.send(Command::Resize {
                columns: 255,
                rows: 30,
            })?;
            session.send(Command::Write("中\r".as_bytes().to_vec()))?;
            let mut reply = [0; 14];
            server.read_exact(&mut reply).await?;
            assert_eq!(
                reply,
                [
                    IAC, SB, NAWS, 0, IAC, IAC, 0, 30, IAC, SE, 0xd6, 0xd0, 13, 10
                ]
            );
            drop(session);
            assert_eq!(server.read(&mut reply).await?, 0);
            Ok::<_, anyhow::Error>(())
        })
        .await??;
        Ok(())
    }

    #[test]
    fn telnet_credentials_are_sent_at_most_once() {
        let mut login = Login {
            username: "name".into(),
            password: Some(String::from("private").into()),
            ..Default::default()
        };
        assert!(login.answer(b"Last login:", true).is_none());
        assert!(login.answer(b"\r\nhost log", true).is_none());
        assert_eq!(login.answer(b"in: ", true).unwrap().as_str(), "name");
        assert!(login.answer(b"login:", true).is_none());
        assert!(login.answer(b"\r\nPassword:", false).is_none());
        assert_eq!(
            login.answer(b"\r\nPassword:", true).unwrap().as_str(),
            "private"
        );
        assert!(login.answer(b"\r\nPassword:", true).is_none());
    }

    #[test]
    fn split_iac_and_subnegotiation() -> Result<()> {
        let mut p = Protocol::default();
        let mut reply = vec![];
        let mut text = vec![];
        for b in [13, 0, IAC, IAC, IAC, WILL, 99, IAC, SB, 9, 1, IAC, SE, 65] {
            text.extend(p.receive(&[b], "xterm", &mut reply)?);
        }
        assert_eq!(text, [13, 255, 65]);
        assert_eq!(reply, [IAC, DONT, 99]);
        Ok(())
    }
}
