//! Per-window operations. The host supplies the SSH lease and storage namespace.
//! A request ID is unique among active requests. Cancellation is silent.
use serde::{Deserialize, Serialize};

pub type Id = u64;

/// Immutable launch parameters for a declarative terminal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalOptions {
    pub title: String,
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Request {
    pub id: Id,
    pub op: Op,
}

impl Request {
    pub fn new(id: Id, op: Op) -> Self {
        Self { id, op }
    }
    pub fn exec(id: Id, command: impl Into<String>) -> Self {
        Self::new(
            id,
            Op::Exec {
                command: command.into(),
                stream: false,
            },
        )
    }
    pub fn stream(id: Id, command: impl Into<String>) -> Self {
        Self::new(
            id,
            Op::Exec {
                command: command.into(),
                stream: true,
            },
        )
    }
    pub fn after(id: Id, milliseconds: u32) -> Self {
        Self::new(id, Op::After(milliseconds))
    }
    pub fn cancel(id: Id) -> Self {
        Self::new(id, Op::Cancel)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    /// Remote SSH exec on the originating session only. Streaming delivers
    /// ordered raw chunks before Exit, which then has empty output buffers.
    Exec {
        command: String,
        stream: bool,
    },
    Cancel,
    After(u32),
    Session,
    Theme,
    Get(String),
    Put(String, String),
    Delete(String),
    ClipboardRead,
    ClipboardWrite(String),
    Confirm(String),
    Notify(String),
    Log(String),
    /// Check whether the command can run without a click. Does not execute it.
    CanRepeat(String),
    /// Retained for decoding ABI 7 guests. New plugins declare ui::terminal.
    OpenTerminal(TerminalOptions),
}

pub const PERMISSIONS: &[&str] = &[
    "terminal.open",
    "ssh.exec",
    "ssh.stream",
    "session",
    "theme",
    "timer",
    "storage",
    "clipboard.read",
    "clipboard.write",
    "ui",
    "log",
];

impl Op {
    pub fn permission(&self) -> Option<&'static str> {
        Some(match self {
            Self::OpenTerminal(_) => "terminal.open",
            Self::Cancel => return None,
            Self::Exec { stream: true, .. } => "ssh.stream",
            Self::Exec { .. } | Self::CanRepeat(_) => "ssh.exec",
            Self::Session => "session",
            Self::Theme => "theme",
            Self::After(_) => "timer",
            Self::Get(_) | Self::Put(..) | Self::Delete(_) => "storage",
            Self::ClipboardRead => "clipboard.read",
            Self::ClipboardWrite(_) => "clipboard.write",
            Self::Notify(_) | Self::Confirm(_) => "ui",
            Self::Log(_) => "log",
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
    Exit {
        code: u32,
        stdout: Vec<u8>,
        stderr: Vec<u8>,
    },
    Session {
        username: String,
        endpoint: String,
    },
    Theme {
        dark: bool,
    },
    Value(Option<String>),
    Confirmed(bool),
    Done,
}
