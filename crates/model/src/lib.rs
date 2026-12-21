//! Saved connection profiles and the host-key trust contract shared by SSH and the vault.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{fmt, net::SocketAddr};
use zeroize::Zeroizing;

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct Endpoint {
    pub address: String,
    pub port: u16,
}

impl fmt::Display for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.address.contains(':') {
            write!(f, "[{}]:{}", self.address, self.port)
        } else {
            write!(f, "{}:{}", self.address, self.port)
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ForwardTarget {
    Local(Endpoint),
    Remote(Endpoint),
    Dynamic,
}

impl ForwardTarget {
    pub fn destination(&self) -> Option<&Endpoint> {
        match self {
            Self::Local(endpoint) | Self::Remote(endpoint) => Some(endpoint),
            Self::Dynamic => None,
        }
    }

    pub fn validate(&self) -> Result<()> {
        if let Some(endpoint) = self.destination() {
            validate_destination(endpoint)?;
        }
        Ok(())
    }

    pub fn summary(&self, port: u16, host: &str) -> String {
        match self {
            Self::Local(dst) => format!("Local:{port} → {host} → {dst}"),
            Self::Remote(dst) => format!("Port {port} on {host} → This device → {dst}"),
            Self::Dynamic => format!("SOCKS proxy on local port {port} through {host}"),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ForwardProfile {
    pub label: String,
    pub host: Option<HostId>,
    pub bind: SocketAddr,
    pub target: ForwardTarget,
}

impl ForwardProfile {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.host.is_some(), "Select a host.");
        ensure!(self.bind.port() != 0, "Enter a port from 1 to 65535.");
        self.target.validate()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SavedForward {
    pub id: i64,
    pub profile: ForwardProfile,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalForwardProfile {
    pub label: String,
    pub host: Option<HostId>,
    pub bind: SocketAddr,
    pub destination: Endpoint,
}

impl LocalForwardProfile {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.label.trim().is_empty(),
            "Enter a forwarding rule label."
        );
        ensure!(self.host.is_some(), "Select an intermediate host.");
        ensure!(self.bind.port() != 0, "Enter a local port from 1 to 65535.");
        validate_local_forward(self.bind, &self.destination)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SavedLocalForward {
    pub id: i64,
    pub profile: LocalForwardProfile,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostGroup {
    pub name: String,
    pub parent: Option<String>,
    pub ssh_port: Option<u16>,
}

pub struct ImportedHost {
    pub profile: HostProfile,
    pub group_path: Vec<String>,
    pub tags: Vec<String>,
    pub password: Option<Zeroizing<String>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SavedSnippet {
    pub id: i64,
    pub label: String,
    pub script: String,
    pub package: Option<i64>,
    pub targets: Vec<HostId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SnippetPackage {
    pub id: i64,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SavedSession {
    Local,
    Host(HostId),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SavedSplit {
    pub upper: SavedSession,
    pub lower: SavedSession,
    pub upper_ratio: f32,
    pub lower_focused: bool,
}

pub fn validate_local_forward(bind: SocketAddr, destination: &Endpoint) -> Result<()> {
    ensure!(
        bind.ip().is_loopback(),
        "The bind address must be loopback."
    );
    validate_destination(destination)
}

fn validate_destination(destination: &Endpoint) -> Result<()> {
    ensure!(
        destination.port != 0,
        "Enter a destination port from 1 to 65535."
    );
    ensure!(
        !destination.address.is_empty()
            && !destination
                .address
                .chars()
                .any(|c| c.is_whitespace() || c.is_control()),
        "Enter a destination hostname or IP address."
    );
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Authentication {
    Password,
    PrivateKey { path: String },
    ManagedKey { id: KeyId },
}

impl Authentication {
    pub fn key_path(&self) -> Option<&str> {
        match self {
            Self::Password | Self::ManagedKey { .. } => None,
            Self::PrivateKey { path } => Some(path),
        }
    }

    pub fn key_id(&self) -> Option<KeyId> {
        match self {
            Self::ManagedKey { id } => Some(*id),
            Self::Password | Self::PrivateKey { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KeyId(pub i64);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeyEntry {
    pub id: KeyId,
    pub label: String,
    pub algorithm: Option<String>,
    pub has_certificate: bool,
}

#[derive(Clone, Eq, PartialEq)]
pub struct KeyDetails {
    pub id: KeyId,
    pub label: String,
    pub algorithm: Option<String>,
    pub private_key: Zeroizing<String>,
    pub public_key: String,
    pub certificate: String,
}

pub trait PrivateKeys: Send + Sync {
    fn private_key(&self, id: KeyId) -> Result<Zeroizing<String>>;
    fn identity(&self, id: KeyId) -> Result<(Zeroizing<String>, String)> {
        Ok((self.private_key(id)?, String::new()))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProxyKind {
    Http,
    Socks5,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SshProxy {
    pub kind: ProxyKind,
    pub endpoint: Endpoint,
    pub username: String,
    pub password: Zeroizing<String>,
}

impl SshProxy {
    pub fn validate(&self) -> Result<()> {
        validate_destination(&self.endpoint)?;
        ensure!(
            !self.username.is_empty() || self.password.is_empty(),
            "Enter a proxy username."
        );
        match self.kind {
            ProxyKind::Http => ensure!(
                !self.username.contains(':'),
                "HTTP usernames cannot contain a colon."
            ),
            ProxyKind::Socks5 => ensure!(
                self.username.len() <= 255 && self.password.len() <= 255,
                "SOCKS5 credentials must be at most 255 bytes each."
            ),
        }
        Ok(())
    }
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SshOptions {
    pub mosh: Option<String>,
    pub encoding: Option<String>,
    pub proxy: Option<SshProxy>,
    pub environment: Vec<(String, String)>,
    // Snapshot the explicitly chosen content so a sync cannot change what runs.
    pub startup: Option<StartupSnippet>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupSnippet {
    pub label: String,
    pub script: String,
}

impl SshOptions {
    pub const MOSH_DEFAULT: &'static str = "mosh-server new -s -l LANG=en_US.UTF-8";

    pub fn validate(&self) -> Result<()> {
        if let Some(command) = &self.mosh {
            ensure!(
                command.len() <= 4096 && !command.chars().any(char::is_control),
                "Invalid Mosh server command"
            );
        }
        if let Some(proxy) = &self.proxy {
            proxy.validate()?;
        }
        let mut names = std::collections::HashSet::new();
        for (name, value) in &self.environment {
            ensure!(
                !name.is_empty()
                    && name.bytes().enumerate().all(|(i, b)| b == b'_'
                        || b.is_ascii_alphabetic()
                        || (i > 0 && b.is_ascii_digit())),
                "Enter a valid variable name."
            );
            ensure!(names.insert(name), "Duplicate variable name.");
            ensure!(!value.contains('\0'), "Invalid variable value.");
        }
        Ok(())
    }
}

/// A single SSH login resolved from a consistent Vault snapshot.
#[derive(Clone)]
pub struct SshLogin {
    pub proxy: Option<SshProxy>,
    pub target: SshTarget,
    pub password: Option<Zeroizing<String>>,
    pub keys: Option<std::sync::Arc<dyn PrivateKeys>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SshTarget {
    pub endpoint: Endpoint,
    pub username: String,
    pub auth: Authentication,
}

impl SshTarget {
    pub fn validate(&self) -> Result<()> {
        self.validate_profile()?;
        ensure!(self.endpoint.port > 0, "Port must be between 1 and 65535.");
        ensure!(!self.username.trim().is_empty(), "Enter the SSH username.");
        ensure!(
            !self.endpoint.address.chars().any(char::is_whitespace),
            "Enter a hostname or IP address."
        );
        Ok(())
    }

    /// The Hosts editor accepts nonempty address text before it is dialed.
    pub fn validate_profile(&self) -> Result<()> {
        ensure!(
            !self.endpoint.address.trim().is_empty()
                && self.endpoint.address.chars().all(|c| !c.is_control()),
            "Enter a hostname or IP address."
        );
        ensure!(
            self.auth.key_path().is_none_or(|path| !path.is_empty()),
            "Enter a private key path."
        );
        Ok(())
    }
}

impl fmt::Display for SshTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.username.is_empty() {
            self.endpoint.fmt(f)
        } else {
            write!(f, "{}@{}", self.username, self.endpoint)
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct HostId(pub i64);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TelnetConfig {
    /// An absent override inherits the terminal theme, even when the current default has the same name.
    pub theme: Option<String>,
    pub port: u16,
    pub username: String,
    pub encoding: String,
}

impl TelnetConfig {
    pub const DEFAULT_ENCODING: &'static str = "UTF-8";
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostProfile {
    pub label: String,
    pub group: String,
    pub agent_forwarding: bool,
    pub host_chain: Vec<HostId>,
    pub ssh_theme: Option<String>,
    pub backspace: BackspaceMode,
    pub telnet: Option<TelnetConfig>,
    pub target: SshTarget,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BackspaceMode {
    #[default]
    Default,
    CtrlH,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TerminalSettings {
    pub theme: String,
    pub font_family: String,
    pub font_size: u16,
    pub brighten_bold_text: bool,
    pub option_is_meta: bool,
    pub right_click_to_paste: bool,
}

impl TerminalSettings {
    pub const DEFAULT_THEME: &'static str = "Terust Dark";
    pub const DEFAULT_FONT_FAMILY: &'static str = "Source Code Pro";
    pub const DEFAULT_FONT_SIZE: u16 = 14;
    pub const MIN_FONT_SIZE: u16 = 4;
    pub const MAX_FONT_SIZE: u16 = 40;

    pub fn normalized(mut self) -> Self {
        if self.theme.trim().is_empty() {
            self.theme = Self::DEFAULT_THEME.to_owned();
        }
        if self.font_family.trim().is_empty() {
            self.font_family = Self::DEFAULT_FONT_FAMILY.to_owned();
        }
        self.font_size = self
            .font_size
            .clamp(Self::MIN_FONT_SIZE, Self::MAX_FONT_SIZE);
        self
    }
}

impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            theme: Self::DEFAULT_THEME.to_owned(),
            font_family: Self::DEFAULT_FONT_FAMILY.to_owned(),
            font_size: Self::DEFAULT_FONT_SIZE,
            brighten_bold_text: false,
            option_is_meta: true,
            right_click_to_paste: false,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Host {
    pub id: HostId,
    /// Local optimistic concurrency token. Never exported in sync records.
    pub revision: i64,
    pub profile: HostProfile,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct KnownHost {
    pub endpoint: Endpoint,
    pub fingerprint: String,
}

/// Keys are scoped to the server address and port, across all usernames and profiles.
pub trait KnownHosts: Send + Sync {
    fn fingerprint(&self, endpoint: &Endpoint) -> Result<Option<String>>;
    /// Insert on first use. An existing, different pin must never be overwritten,
    /// including when two first-use prompts are answered concurrently.
    fn trust(&self, endpoint: &Endpoint, fingerprint: &str) -> Result<()>;
    /// Replace only the pin the user reviewed during an explicit key change.
    fn replace_trusted_key(&self, previous: &KnownHost, fingerprint: &str) -> Result<()>;
}
