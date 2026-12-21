//! Parse explicitly chosen import formats without reading the user's SSH configuration.
mod known_hosts;
use anyhow::{Context, Result, ensure};
pub use known_hosts::{KnownHostsImport, known_hosts};
use std::io::Read;
use terust_model::{Authentication, Endpoint, HostProfile, ImportedHost, SshTarget};
use zeroize::Zeroizing;

pub struct Preview {
    pub hosts: Vec<ImportedHost>,
    pub messages: Vec<String>,
}

pub fn hosts_csv(input: impl Read) -> Result<Preview> {
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(input);
    let headers = reader.headers().context("Read the CSV headers")?.clone();
    let index = |name| headers.iter().position(|header| header.trim() == name);
    let address_column = index("Hostname/IP").context("The CSV needs a Hostname/IP column")?;
    let [label, protocol, port, user, password, group, tags] = [
        "Label", "Protocol", "Port", "Username", "Password", "Groups", "Tags",
    ]
    .map(index);
    let mut hosts = Vec::new();
    let mut messages = Vec::new();
    for (record, raw) in reader.records().enumerate() {
        let raw = match raw {
            Ok(row) => row,
            Err(_) => {
                messages.push(format!("Row {} could not be read.", record + 2));
                continue;
            }
        };
        let line = raw
            .position()
            .map_or(record as u64 + 2, csv::Position::line);
        let value = |column: Option<usize>| column.and_then(|index| raw.get(index)).unwrap_or("");
        let address = value(Some(address_column)).trim();
        if address.is_empty() || address.chars().any(|c| c.is_control() || c.is_whitespace()) {
            messages.push(format!("Row {line} needs a hostname or IP address."));
            continue;
        }
        let protocol = value(protocol).trim();
        if !protocol.is_empty() && !protocol.eq_ignore_ascii_case("ssh") {
            messages.push(format!("Row {line} uses an unsupported protocol."));
            continue;
        }
        let port_field = value(port).trim();
        let ssh_port = port_field.parse::<u16>().ok().filter(|port| *port != 0);
        if ssh_port.is_none() && !port_field.is_empty() {
            messages.push(format!("Row {line} will use port 22."));
        }
        let group_path: Vec<_> = fields(value(group), '/');
        let label = value(label).trim();
        let password = value(password);
        hosts.push(ImportedHost {
            profile: HostProfile {
                label: if label.is_empty() { address } else { label }.to_owned(),
                target: SshTarget {
                    endpoint: Endpoint {
                        address: address.into(),
                        port: ssh_port.unwrap_or(22),
                    },
                    username: value(user).trim().into(),
                    auth: Authentication::Password,
                },
                group: group_path.last().cloned().unwrap_or_default(),
                agent_forwarding: false,
                host_chain: Vec::new(),
                ssh_theme: None,
                telnet: None,
                backspace: Default::default(),
            },
            group_path,
            tags: fields(value(tags), ','),
            password: (!password.is_empty()).then(|| Zeroizing::new(password.to_owned())),
        });
    }
    ensure!(
        !hosts.is_empty() || !messages.is_empty(),
        "The CSV has no host rows"
    );
    Ok(Preview { hosts, messages })
}

fn fields(input: &str, separator: char) -> Vec<String> {
    input
        .split(separator)
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_duplicate_rows_and_preserves_csv_quoting_and_passwords() {
        let data = r#"Groups,Label,Tags,Hostname/IP,Protocol,Port,Username,Password
Lab/QA,"Same, host","http,db",loopback.test,ssh,2224,qa," secret "
Lab/QA,"Same, host","http,db",loopback.test,ssh,2224,qa,
,Fallback,,fallback.test,ssh,no,qa,
,Missing,,,ssh,22,qa,
"#;
        let preview = hosts_csv(data.as_bytes()).unwrap();
        assert_eq!(preview.hosts.len(), 3);
        assert_eq!(preview.hosts[0].profile, preview.hosts[1].profile);
        assert_eq!(preview.hosts[0].group_path, ["Lab", "QA"]);
        assert_eq!(preview.hosts[0].tags, ["http", "db"]);
        assert_eq!(
            preview.hosts[0].password.as_ref().unwrap().as_str(),
            " secret "
        );
        assert_eq!(preview.hosts[2].profile.target.endpoint.port, 22);
        assert_eq!(preview.messages.len(), 2);
    }
}
