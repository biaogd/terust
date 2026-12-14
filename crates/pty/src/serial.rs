//! Serial transport for terminal tabs. Only open a device after the user selects Connect.
use anyhow::{Result, ensure};
use encoding_rs::{Encoding, UTF_8};
pub use serial2::{CharSize, Parity, StopBits};
use serial2::{FlowControl, SerialPort, Settings};
use std::{io::ErrorKind, path::PathBuf, time::Duration};
use terust_session::{Backend, Command, Event, ExitReason};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Flow {
    #[default]
    None,
    RtsCts,
    DsrDtr,
    XonXoff,
}

#[derive(Clone)]
pub struct Config {
    pub port: PathBuf,
    pub baud: u32,
    pub bits: CharSize,
    pub stop: StopBits,
    pub flow: Flow,
    pub parity: Parity,
    pub charset: &'static str,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port: PathBuf::new(),
            baud: 9600,
            bits: CharSize::Bits8,
            stop: StopBits::One,
            flow: Flow::None,
            parity: Parity::None,
            charset: "UTF-8",
        }
    }
}

pub fn ports() -> std::io::Result<Vec<PathBuf>> {
    let mut ports = SerialPort::available_ports()?;
    ports.sort();
    Ok(ports)
}

impl Config {
    fn configure(&self, mut settings: Settings) -> std::io::Result<Settings> {
        settings.set_raw();
        settings.set_baud_rate(self.baud)?;
        settings.set_char_size(self.bits);
        settings.set_stop_bits(self.stop);
        settings.set_parity(self.parity);
        settings.set_flow_control(match self.flow {
            Flow::None | Flow::DsrDtr => FlowControl::None,
            Flow::RtsCts => FlowControl::RtsCts,
            Flow::XonXoff => FlowControl::XonXoff,
        });
        #[cfg(target_os = "macos")]
        {
            // Darwin sys/termios.h CDTR_IFLOW | CDSR_OFLOW, absent from serial2.
            const DTR_DSR: u64 = 0x00040000 | 0x00080000;
            let flags = &mut settings.as_termios_mut().c_cflag;
            *flags &= !DTR_DSR;
            if self.flow == Flow::DsrDtr {
                *flags |= DTR_DSR;
            }
        }
        #[cfg(not(target_os = "macos"))]
        if self.flow == Flow::DsrDtr {
            return Err(ErrorKind::Unsupported.into());
        }
        Ok(settings)
    }
}

pub fn connect(config: Config, backend: Backend) {
    std::thread::spawn(move || {
        let result = (|| -> Result<()> {
            let encoding = Encoding::for_label(config.charset.as_bytes())
                .ok_or_else(|| anyhow::anyhow!("Unsupported character encoding"))?;
            if backend.commands.is_closed() {
                return Ok(());
            }
            let device = SerialPort::open(&config.port, |s| config.configure(s))?;
            serve(device, encoding, &backend)
        })();
        let reason = match result {
            Ok(()) => ExitReason::Disconnected,
            Err(error) => ExitReason::Failed(format!("{}: {error}", config.port.display())),
        };
        let _ = backend.events.send_blocking(Event::Finished(reason));
    });
}

fn serve(mut device: SerialPort, encoding: &'static Encoding, backend: &Backend) -> Result<()> {
    device.set_read_timeout(Duration::from_millis(15))?;
    device.set_write_timeout(Duration::from_secs(2))?;
    backend
        .events
        .send_blocking(Event::Connected)
        .map_err(|_| anyhow::anyhow!("Tab closed"))?;
    let mut buf = [0u8; 8192];
    let mut decoder = encoding.new_decoder_without_bom_handling();
    while !backend.commands.is_closed() {
        for _ in 0..64 {
            let Ok(command) = backend.commands.try_recv() else {
                break;
            };
            if let Command::Write(data) = command {
                if encoding == UTF_8 || data.is_ascii() {
                    device.write_all(&data)?;
                } else {
                    let (bytes, _, loss) = encoding.encode(std::str::from_utf8(&data)?);
                    ensure!(!loss, "Input cannot be represented in {}", encoding.name());
                    device.write_all(&bytes)?;
                }
            }
        }
        let n = match device.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::TimedOut | ErrorKind::Interrupted | ErrorKind::WouldBlock
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        let bytes = if encoding == UTF_8 {
            buf[..n].to_vec()
        } else {
            let mut text = String::with_capacity(decoder.max_utf8_buffer_length(n).unwrap());
            let (_, read, _) = decoder.decode_to_string(&buf[..n], &mut text, false);
            ensure!(read == n, "Serial decoding failed");
            text.into_bytes()
        };
        if !bytes.is_empty() && backend.events.send_blocking(Event::Data(bytes)).is_err() {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn virtual_pair_is_bidirectional_and_releases_on_close() {
        // Darwin pseudo-terminals do not implement the hardware IOSSIOSPEED ioctl.
        use nix::sys::termios::{SetArg, cfmakeraw, tcgetattr, tcsetattr};
        let pair = nix::pty::openpty(None, None).unwrap();
        let mut attrs = tcgetattr(&pair.slave).unwrap();
        cfmakeraw(&mut attrs);
        tcsetattr(&pair.slave, SetArg::TCSANOW, &attrs).unwrap();
        let device = SerialPort::from(pair.slave);
        let mut peer = SerialPort::from(pair.master);
        peer.set_read_timeout(Duration::from_secs(2)).unwrap();
        let (session, backend) = terust_session::channel();
        let worker = std::thread::spawn(move || serve(device, encoding_rs::GBK, &backend));
        assert!(matches!(
            session.events().recv_blocking(),
            Ok(Event::Connected)
        ));
        session
            .send(Command::Write("中".as_bytes().to_vec()))
            .unwrap();
        let mut data = [0; 2];
        peer.read_exact(&mut data).unwrap();
        assert_eq!(data, [0xd6, 0xd0]);
        peer.write_all(&data).unwrap();
        assert!(
            matches!(session.events().recv_blocking(), Ok(Event::Data(v)) if v == "中".as_bytes())
        );
        drop(session);
        worker.join().unwrap().unwrap();
    }

    #[test]
    fn missing_device_reports_error() {
        let (session, backend) = terust_session::channel();
        connect(Config::default(), backend);
        assert!(matches!(
            session.events().recv_blocking(),
            Ok(Event::Finished(ExitReason::Failed(_)))
        ));
    }
}
