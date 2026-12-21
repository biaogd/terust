use anyhow::{Result, bail, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::net::IpAddr;
use terust_model::{Endpoint, ProxyKind, SshProxy};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

// Also works on a direct-tcpip stream from the previous jump. Never resolve
// destination names locally or retry a failed tunnel with a direct dial.
pub(super) async fn tunnel<S: AsyncRead + AsyncWrite + Unpin>(
    socket: &mut S,
    proxy: &SshProxy,
    target: &Endpoint,
) -> Result<()> {
    match proxy.kind {
        ProxyKind::Http => http(socket, proxy, target).await,
        ProxyKind::Socks5 => socks(socket, proxy, target).await,
    }
}

async fn http<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    proxy: &SshProxy,
    target: &Endpoint,
) -> Result<()> {
    ensure!(
        target
            .address
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".:-_".contains(&b)),
        "Invalid HTTP CONNECT destination"
    );
    let mut request = Zeroizing::new(format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\n"));
    if !proxy.username.is_empty() {
        let credentials = Zeroizing::new(format!("{}:{}", proxy.username, proxy.password.as_str()));
        request.push_str("Proxy-Authorization: Basic ");
        STANDARD.encode_string(credentials.as_bytes(), &mut request);
        request.push_str("\r\n");
    }
    request.push_str("\r\n");
    s.write_all(request.as_bytes()).await?;
    s.flush().await?;
    // A buffered reader could swallow the beginning of the SSH banner.
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        ensure!(header.len() < 16384, "HTTP proxy headers too large");
        header.push(s.read_u8().await?);
    }
    let status = header.split(|&b| b == b'\r').next().unwrap_or_default();
    let mut words = std::str::from_utf8(status)?.split_ascii_whitespace();
    ensure!(
        matches!(words.next(), Some("HTTP/1.0" | "HTTP/1.1")),
        "Invalid HTTP proxy response"
    );
    let code: u16 = words.next().unwrap_or_default().parse()?;
    ensure!((200..300).contains(&code), "HTTP CONNECT refused ({code})");
    Ok(())
}

async fn socks<S: AsyncRead + AsyncWrite + Unpin>(
    s: &mut S,
    proxy: &SshProxy,
    target: &Endpoint,
) -> Result<()> {
    let method = if proxy.username.is_empty() { 0 } else { 2 };
    s.write_all(&[5, 1, method]).await?;
    s.flush().await?;
    ensure!(
        s.read_u16().await? == 0x0500 + u16::from(method),
        "SOCKS5 authentication method rejected"
    );
    if method == 2 {
        let mut auth = Zeroizing::new(vec![1, u8::try_from(proxy.username.len())?]);
        auth.extend_from_slice(proxy.username.as_bytes());
        auth.push(u8::try_from(proxy.password.len())?);
        auth.extend_from_slice(proxy.password.as_bytes());
        s.write_all(&auth).await?;
        s.flush().await?;
        ensure!(
            s.read_u16().await? == 0x0100,
            "SOCKS5 authentication failed"
        );
    }
    let mut request = vec![5, 1, 0];
    match target.address.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            request.push(1);
            request.extend(ip.octets());
        }
        Ok(IpAddr::V6(ip)) => {
            request.push(4);
            request.extend(ip.octets());
        }
        Err(_) => {
            request.extend([3, u8::try_from(target.address.len())?]);
            request.extend_from_slice(target.address.as_bytes());
        }
    }
    request.extend(target.port.to_be_bytes());
    s.write_all(&request).await?;
    s.flush().await?;
    ensure!(s.read_u8().await? == 5, "Invalid SOCKS5 reply");
    let status = s.read_u8().await?;
    ensure!(status == 0, "SOCKS5 CONNECT refused ({status})");
    ensure!(s.read_u8().await? == 0, "Invalid SOCKS5 reply");
    let len = match s.read_u8().await? {
        1 => 4,
        4 => 16,
        3 => usize::from(s.read_u8().await?),
        _ => bail!("Invalid SOCKS5 address"),
    };
    s.read_exact(&mut [0; 257][..len + 2]).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn socks_authentication_remote_dns_and_banner() -> Result<()> {
        let (mut client, mut server) = tokio::io::duplex(256);
        let proxy = SshProxy {
            kind: ProxyKind::Socks5,
            endpoint: Endpoint {
                address: "localhost".into(),
                port: 1080,
            },
            username: "u".into(),
            password: String::from("p").into(),
        };
        let dest = Endpoint {
            address: "lan".into(),
            port: 22,
        };
        server
            .write_all(&[5, 2, 1, 0, 5, 0, 0, 3, 1, b'a', 0, 0, b'S'])
            .await?;
        tunnel(&mut client, &proxy, &dest).await?;
        assert_eq!(client.read_u8().await?, b'S');
        let mut bytes = [0; 18];
        server.read_exact(&mut bytes).await?;
        assert_eq!(
            bytes,
            [
                5, 1, 2, 1, 1, b'u', 1, b'p', 5, 1, 0, 3, 3, b'l', b'a', b'n', 0, 22
            ]
        );
        server.write_all(&[5, 0]).await?;
        assert!(tunnel(&mut client, &proxy, &dest).await.is_err());
        let mut http = proxy;
        http.kind = ProxyKind::Http;
        server
            .write_all(b"HTTP/1.1 407 Auth required\r\n\r\n")
            .await?;
        assert!(tunnel(&mut client, &http, &dest).await.is_err());
        Ok(())
    }
}
