//! Messages exchanged between a session owner and one terminal backend.
pub mod codec;
pub mod telnet;
use async_channel::{Receiver, Sender};
use tokio::sync::oneshot;
use zeroize::Zeroizing;
mod input;
pub use input::{CommandReceiver, CommandSender};

pub const INITIAL_SIZE: (u16, u16) = (80, 24);
const OUTPUT_QUEUE_CAPACITY: usize = 64;

pub enum Command {
    Write(Vec<u8>),
    Resize { columns: u16, rows: u16 },
}

pub struct HostKey {
    pub endpoint: String,
    pub algorithm: String,
    pub fingerprint: String,
    pub previous_fingerprint: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustDecision {
    Reject,
    Once,
    Save,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SecretKind {
    Password,
    KeyPassphrase,
}

pub struct ChallengeField {
    pub label: String,
    pub echo: bool,
}

pub struct AuthChallenge {
    pub name: String,
    pub instructions: String,
    pub fields: Vec<ChallengeField>,
}

pub enum AuthPrompt {
    Username(oneshot::Sender<String>),
    Trust(HostKey, oneshot::Sender<TrustDecision>),
    Secret(SecretKind, oneshot::Sender<Zeroizing<String>>),
    Challenge(AuthChallenge, oneshot::Sender<Vec<Zeroizing<String>>>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum ExitReason {
    Exited(u32),
    Disconnected,
    TimedOut,
    Failed(String),
}

pub enum Event {
    Data(Vec<u8>),
    Connected,
    /// The following prompts belong to this hop. None returns to the destination.
    JumpHost(Option<String>),
    Prompt(AuthPrompt),
    Finished(ExitReason),
}

/// The view owns this handle. Dropping it cancels pending authentication and wakes both queues.
pub struct Session {
    commands: CommandSender,
    events: Receiver<Event>,
}

pub struct Backend {
    pub commands: CommandReceiver,
    pub events: Sender<Event>,
}

pub fn channel() -> (Session, Backend) {
    let (tx, commands) = input::channel();
    let (events, rx) = async_channel::bounded(OUTPUT_QUEUE_CAPACITY);
    (
        Session {
            commands: tx,
            events: rx,
        },
        Backend { commands, events },
    )
}

impl Session {
    pub fn input(&self) -> CommandSender {
        self.commands.clone()
    }
    pub fn send(&self, command: Command) -> Result<(), async_channel::TrySendError<Command>> {
        self.commands.try_send(command)
    }
    pub fn events(&self) -> &Receiver<Event> {
        &self.events
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.commands.close();
        self.events.close();
    }
}
