use anyhow::Result;
use russh::{
    Channel, ChannelId, MethodKind, Pty,
    keys::{Algorithm, PrivateKey, PublicKey},
    server::{self, Auth, ChannelOpenHandle, Msg, Response, Server, Session, VerifiedPublicKey},
};
use std::{borrow::Cow, net::Ipv4Addr, sync::Arc, time::Duration};
use tokio::{net::TcpListener, sync::oneshot, task::JoinHandle};

pub const USER: &str = "loopback-qa";
pub const PASSWORD: &str = "synthetic-fixture-only";
pub const GREETING: &[u8] = b"PASSWORD_AUTH_READY\r\n";
pub const INTERACTIVE_GREETING: &[u8] = b"KEYBOARD_INTERACTIVE_READY\r\n";
pub const COMBINED_GREETING: &[u8] = b"PUBLIC_KEY_AND_VERIFICATION_READY\r\n";
pub const VERIFICATION_CODE: &str = "024681";

#[derive(Clone)]
enum AuthenticationFixture {
    Password,
    Interactive,
    KeyThenInteractive(Arc<PublicKey>),
}

#[cfg(feature = "plugins")]
type Responses = Arc<std::sync::Mutex<std::collections::VecDeque<(String, CommandOutput)>>>;

#[cfg(feature = "plugins")]
#[derive(Clone, serde::Deserialize)]
#[serde(untagged)]
pub enum CommandOutput {
    Stdout(String),
    Failure { stderr: String, code: u32 },
}

pub struct AuthServer {
    #[cfg(feature = "plugins")]
    pub responses: Responses,
    pub port: u16,
    stop: Option<oneshot::Sender<()>>,
    task: JoinHandle<std::io::Result<()>>,
}

impl AuthServer {
    pub async fn start() -> Result<Self> {
        Self::start_on(0, Self::new_key()?).await
    }

    pub async fn start_interactive() -> Result<Self> {
        Self::listen(0, Self::new_key()?, AuthenticationFixture::Interactive).await
    }

    pub async fn start_combined(key: PublicKey) -> Result<Self> {
        Self::listen(
            0,
            Self::new_key()?,
            AuthenticationFixture::KeyThenInteractive(Arc::new(key)),
        )
        .await
    }

    pub fn new_key() -> Result<PrivateKey> {
        Ok(PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)?)
    }

    pub async fn start_on(port: u16, key: PrivateKey) -> Result<Self> {
        Self::listen(port, key, AuthenticationFixture::Password).await
    }

    async fn listen(port: u16, key: PrivateKey, auth: AuthenticationFixture) -> Result<Self> {
        Self::listen_with_preferences(port, key, auth, russh::Preferred::DEFAULT).await
    }

    pub async fn with_algorithms(preferred: russh::Preferred) -> Result<Self> {
        Self::listen_with_preferences(
            0,
            Self::new_key()?,
            AuthenticationFixture::Password,
            preferred,
        )
        .await
    }

    async fn listen_with_preferences(
        port: u16,
        key: PrivateKey,
        auth: AuthenticationFixture,
        preferred: russh::Preferred,
    ) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
        let port = listener.local_addr()?.port();
        let first_method = match &auth {
            AuthenticationFixture::Password => MethodKind::Password,
            AuthenticationFixture::Interactive => MethodKind::KeyboardInteractive,
            AuthenticationFixture::KeyThenInteractive(_) => MethodKind::PublicKey,
        };
        let config = server::Config {
            preferred,
            keys: vec![key],
            methods: [first_method].as_slice().into(),
            auth_rejection_time: Duration::from_millis(50),
            ..Default::default()
        };
        #[cfg(feature = "plugins")]
        let responses = Responses::default();
        let mut fixture = Fixture {
            #[cfg(feature = "plugins")]
            terminal: None,
            auth,
            #[cfg(feature = "plugins")]
            shell_open: false,
            #[cfg(feature = "plugins")]
            responses: responses.clone(),
            key_accepted: false,
            step: Step::Notice,
        };
        let (stop, stop_signal) = oneshot::channel();
        let task = tokio::spawn(async move {
            let mut server = fixture.run_on_socket(Arc::new(config), &listener);
            let shutdown = server.handle();
            tokio::select! {
                result = &mut server => result,
                _ = stop_signal => {
                    shutdown.shutdown("Test SSH service stopped".into());
                    server.await
                }
            }
        });
        Ok(Self {
            #[cfg(feature = "plugins")]
            responses,
            port,
            stop: Some(stop),
            task,
        })
    }

    pub async fn stop(mut self) -> Result<()> {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        (&mut self.task).await??;
        Ok(())
    }
}

impl Drop for AuthServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Clone, Copy)]
enum Step {
    Notice,
    AccessCode,
    VerificationCode,
}

struct Fixture {
    #[cfg(feature = "plugins")]
    terminal: Option<ChannelId>,
    auth: AuthenticationFixture,
    key_accepted: bool,
    #[cfg(feature = "plugins")]
    shell_open: bool,
    #[cfg(feature = "plugins")]
    responses: Responses,
    step: Step,
}

fn challenge(instructions: &'static str, prompts: &[(&'static str, bool)]) -> Auth {
    Auth::Partial {
        name: Cow::Borrowed("Lab sign-in"),
        instructions: Cow::Borrowed(instructions),
        prompts: Cow::Owned(
            prompts
                .iter()
                .map(|&(label, echo)| (Cow::Borrowed(label), echo))
                .collect(),
        ),
    }
}

impl Server for Fixture {
    type Handler = Self;

    fn new_client(&mut self, _: Option<std::net::SocketAddr>) -> Self {
        Self {
            #[cfg(feature = "plugins")]
            terminal: None,
            auth: self.auth.clone(),
            #[cfg(feature = "plugins")]
            shell_open: false,
            #[cfg(feature = "plugins")]
            responses: self.responses.clone(),
            key_accepted: false,
            step: Step::Notice,
        }
    }
}

impl server::Handler for Fixture {
    type Error = anyhow::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth> {
        Ok(
            if matches!(self.auth, AuthenticationFixture::Password)
                && user == USER
                && password == PASSWORD
            {
                Auth::Accept
            } else {
                Auth::reject()
            },
        )
    }

    async fn auth_publickey(&mut self, user: &str, key: VerifiedPublicKey<'_>) -> Result<Auth> {
        let AuthenticationFixture::KeyThenInteractive(expected) = &self.auth else {
            return Ok(Auth::reject());
        };
        if user != USER || key.public_key.key_data() != expected.key_data() {
            return Ok(Auth::reject());
        }
        self.key_accepted = true;
        Ok(Auth::Reject {
            proceed_with_methods: Some([MethodKind::KeyboardInteractive].as_slice().into()),
            partial_success: true,
        })
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _: &str,
        response: Option<Response<'a>>,
    ) -> Result<Auth> {
        if user != USER {
            return Ok(Auth::reject());
        }
        match self.auth {
            AuthenticationFixture::Password => return Ok(Auth::reject()),
            AuthenticationFixture::KeyThenInteractive(_) if !self.key_accepted => {
                return Ok(Auth::reject());
            }
            AuthenticationFixture::KeyThenInteractive(_) => {
                return Ok(match response {
                    None => challenge(
                        "Public key accepted. Enter the verification code.",
                        &[("Verification code", false)],
                    ),
                    Some(mut answers) => {
                        if answers
                            .next()
                            .is_some_and(|code| code.as_ref() == VERIFICATION_CODE.as_bytes())
                            && answers.next().is_none()
                        {
                            Auth::Accept
                        } else {
                            Auth::reject()
                        }
                    }
                });
            }
            AuthenticationFixture::Interactive => {}
        }
        let Some(response) = response else {
            self.step = Step::Notice;
            return Ok(challenge("Continue to the two verification steps.", &[]));
        };
        let answers: Vec<_> = response.collect();
        Ok(match (self.step, answers.as_slice()) {
            (Step::Notice, []) => {
                self.step = Step::AccessCode;
                challenge(
                    "Enter the lab identifier and access code.",
                    &[("Lab identifier", true), ("Access code", false)],
                )
            }
            (Step::AccessCode, [lab, code])
                if lab.as_ref() == b"qa-lab" && code.as_ref() == b"lab-secret" =>
            {
                self.step = Step::VerificationCode;
                challenge(
                    "Enter the second verification code.",
                    &[("Verification code", false)],
                )
            }
            (Step::VerificationCode, [code]) if code.as_ref() == VERIFICATION_CODE.as_bytes() => {
                Auth::Accept
            }
            _ => Auth::reject(),
        })
    }

    async fn channel_open_session(
        &mut self,
        _: Channel<Msg>,
        reply: ChannelOpenHandle,
        _: &mut Session,
    ) -> Result<()> {
        reply.accept().await;
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _term: &str,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        _: &[(Pty, u32)],
        session: &mut Session,
    ) -> Result<()> {
        #[cfg(feature = "plugins")]
        if self.shell_open {
            if _term == "fixture-denied" {
                session.channel_failure(channel)?;
                return Ok(());
            }
            self.terminal = Some(channel);
        }
        session.channel_success(channel)?;
        Ok(())
    }

    #[cfg(feature = "plugins")]
    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        _: u32,
        _: u32,
        _: u32,
        _: u32,
        session: &mut Session,
    ) -> Result<()> {
        if self.terminal == Some(channel) {
            session.data(channel, b"PTY_RESIZED\r\n".to_vec())?;
        }
        Ok(())
    }

    #[cfg(feature = "plugins")]
    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<()> {
        // A second SSH login gets a fresh handler and cannot pass this check.
        anyhow::ensure!(
            self.shell_open,
            "Expected the original interactive transport"
        );
        let cmd = std::str::from_utf8(data)?;
        if cmd == "fixture-output" {
            session.channel_success(channel)?;
            session.data(channel, b"stdout".to_vec())?;
            session.extended_data(channel, 1, b"stderr".to_vec())?;
            session.exit_status_request(channel, 7)?;
            session.eof(channel)?;
            session.close(channel)?;
            return Ok(());
        }
        let Some((expected, output)) = self.responses.lock().unwrap().pop_front() else {
            session.channel_failure(channel)?;
            return Ok(());
        };
        anyhow::ensure!(cmd == expected, "Unexpected fixture command: {cmd}");
        session.channel_success(channel)?;
        let code = match output {
            CommandOutput::Stdout(stdout) => {
                session.data(channel, stdout.into_bytes())?;
                if self.terminal == Some(channel) {
                    return Ok(());
                }
                0
            }
            CommandOutput::Failure { stderr, code } => {
                session.extended_data(channel, 1, stderr.into_bytes())?;
                code
            }
        };
        session.exit_status_request(channel, code)?;
        session.eof(channel)?;
        session.close(channel)?;
        Ok(())
    }

    async fn shell_request(&mut self, channel: ChannelId, session: &mut Session) -> Result<()> {
        #[cfg(feature = "plugins")]
        {
            self.shell_open = true;
        }
        session.channel_success(channel)?;
        session.data(
            channel,
            match self.auth {
                AuthenticationFixture::Password => GREETING,
                AuthenticationFixture::Interactive => INTERACTIVE_GREETING,
                AuthenticationFixture::KeyThenInteractive(_) => COMBINED_GREETING,
            },
        )?;
        Ok(())
    }

    async fn data(&mut self, channel: ChannelId, data: &[u8], session: &mut Session) -> Result<()> {
        #[cfg(feature = "plugins")]
        if self.terminal == Some(channel) && data.ends_with(b"\r") {
            self.terminal = None;
            session.exit_status_request(channel, 0)?;
            session.eof(channel)?;
            session.close(channel)?;
            return Ok(());
        }
        session.data(channel, data.to_vec())?;
        Ok(())
    }
}
