//! SOCKS5 CONNECT. Pass hostnames to the SSH server without local DNS resolution.
use anyhow::{Result, bail, ensure};
use std::net::{Ipv4Addr, Ipv6Addr};
use terust_model::Endpoint;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

pub(super) async fn reply(socket: &mut TcpStream, status: u8) -> Result<()> {
    // direct-tcpip does not return the server's outbound socket address.
    socket
        .write_all(&[5, status, 0, 1, 0, 0, 0, 0, 0, 0])
        .await?;
    Ok(())
}

pub(super) async fn request(socket: &mut TcpStream) -> Result<Endpoint> {
    ensure!(socket.read_u8().await? == 5, "Expected SOCKS5");
    let mut methods = vec![0; socket.read_u8().await? as usize];
    socket.read_exact(&mut methods).await?;
    if !methods.contains(&0) {
        socket.write_all(&[5, 255]).await?;
        bail!("No compatible SOCKS authentication method");
    }
    socket.write_all(&[5, 0]).await?;
    let mut header = [0; 4];
    socket.read_exact(&mut header).await?;
    if header[0] != 5 || header[2] != 0 {
        reply(socket, 1).await?;
        bail!("Invalid SOCKS request");
    }
    if header[1] != 1 {
        reply(socket, 7).await?;
        bail!("Only SOCKS CONNECT is supported");
    }
    let address = match header[3] {
        1 => Ipv4Addr::from(socket.read_u32().await?).to_string(),
        4 => Ipv6Addr::from(socket.read_u128().await?).to_string(),
        3 => {
            let mut name = vec![0; socket.read_u8().await? as usize];
            socket.read_exact(&mut name).await?;
            if name.is_empty() || !name.iter().all(u8::is_ascii_graphic) {
                reply(socket, 8).await?;
                bail!("Invalid SOCKS hostname");
            }
            String::from_utf8(name)?
        }
        _ => {
            reply(socket, 8).await?;
            bail!("Unsupported SOCKS address type");
        }
    };
    let port = socket.read_u16().await?;
    if port == 0 {
        reply(socket, 1).await?;
        bail!("Invalid SOCKS port");
    }
    Ok(Endpoint { address, port })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn parses_ipv6_and_rejects_unsupported_commands_and_empty_names() -> Result<()> {
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        let mut ipv6 = vec![5, 1, 0, 4];
        ipv6.extend(Ipv6Addr::LOCALHOST.octets());
        ipv6.extend(8080u16.to_be_bytes());
        for (frame, expected) in [
            (ipv6, 0),
            (vec![5, 3, 0, 1], 7),
            (vec![5, 1, 0, 3, 0], 8),
            (vec![5, 1, 0, 1, 127, 0, 0, 1, 0, 0], 1),
        ] {
            let mut client = TcpStream::connect(listener.local_addr()?).await?;
            let (mut server, _) = listener.accept().await?;
            client.write_all(&[5, 1, 0]).await?;
            client.write_all(&frame).await?;
            client.shutdown().await?;
            let result = request(&mut server).await;
            drop(server);
            let mut reply = Vec::new();
            client.read_to_end(&mut reply).await?;
            assert_eq!(reply[..2], [5, 0]);
            if expected == 0 {
                let dst = result?;
                assert_eq!(dst.address, "::1");
                assert_eq!(dst.port, 8080);
            } else {
                assert!(result.is_err());
                assert_eq!(reply[2..4], [5, expected]);
            }
        }
        Ok(())
    }
}
