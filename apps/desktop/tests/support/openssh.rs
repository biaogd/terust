use anyhow::{Result, ensure};
use std::{
    fs,
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::Path,
    process::{Child, Command, Stdio},
    time::Duration,
};

pub struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn key(path: &Path, pass: &str) -> Result<()> {
    ensure!(
        Command::new("/usr/bin/ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", pass, "-f"])
            .arg(path)
            .status()?
            .success(),
        "ssh-keygen failed"
    );
    Ok(())
}

pub async fn start_openssh(dir: &Path, user: &str, session_config: &str) -> Result<(Server, u16)> {
    key(&dir.join("server"), "")?;
    let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?
        .local_addr()?
        .port();
    // Keep interactive zsh sessions independent of the developer's prompt
    // plugins and startup commands, including during multi-hop tests.
    let zsh_env = if cfg!(target_os = "macos") {
        "SetEnv ZDOTDIR=/var/empty\n"
    } else {
        ""
    };
    fs::write(
        dir.join("sshd.conf"),
        format!(
            "ListenAddress 127.0.0.1\nPort {port}\nHostKey \"{0}/server\"\nAuthorizedKeysFile \"{0}/identity.pub\"\nPidFile \"{0}/pid\"\nAllowUsers {user}\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nUsePAM no\nStrictModes no\n{zsh_env}{session_config}\n",
            dir.display()
        ),
    )?;
    let mut server = Server(
        Command::new("/usr/sbin/sshd")
            .args(["-D", "-e", "-f"])
            .arg(dir.join("sshd.conf"))
            .stderr(Stdio::from(fs::File::create(dir.join("server.log"))?))
            .spawn()?,
    );
    for _ in 0..100 {
        ensure!(
            server.0.try_wait()?.is_none(),
            "sshd stopped: {}",
            fs::read_to_string(dir.join("server.log"))?
        );
        if TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_ok() {
            return Ok((server, port));
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    anyhow::bail!("The isolated OpenSSH listener did not start")
}
