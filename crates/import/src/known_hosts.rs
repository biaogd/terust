use anyhow::{Result, ensure};
use ssh_key::{
    HashAlg,
    known_hosts::{Entry, HostPatterns, Marker},
};
use std::{
    collections::{HashMap, HashSet},
    io::Read,
    net::Ipv6Addr,
};
use terust_model::{Endpoint, KnownHost};

pub struct KnownHostsImport {
    pub entries: Vec<KnownHost>,
    pub skipped: usize,
}

fn endpoint(pattern: &str) -> Option<Endpoint> {
    let (address, port) = if let Some(rest) = pattern.strip_prefix('[') {
        let (address, port) = rest.rsplit_once("]:")?;
        (address, port.parse::<u16>().ok()?)
    } else {
        (pattern, 22)
    };
    if port == 0
        || address.is_empty()
        || address.len() > 255
        || address.contains(['*', '?', '!', '|', '[', ']', '@', '/', '#', '\\'])
        || address.chars().any(|c| c.is_control() || c.is_whitespace())
        || (address.contains(':') && address.parse::<Ipv6Addr>().is_err())
    {
        return None;
    }
    Some(Endpoint {
        address: address.into(),
        port,
    })
}

/// Only concrete endpoints can be represented by the Vault's one-key-per-port model.
pub fn known_hosts(reader: impl Read) -> Result<KnownHostsImport> {
    const LIMIT: u64 = 16 * 1024 * 1024;
    let mut data = zeroize::Zeroizing::new(String::new());
    reader.take(LIMIT + 1).read_to_string(&mut data)?;
    ensure!(
        data.len() as u64 <= LIMIT,
        "Choose a known_hosts file under 16 MiB."
    );
    let mut entries: Vec<KnownHost> = vec![];
    let mut skipped = 0;
    let mut index = HashMap::new();
    let mut revoked = HashSet::new();
    for raw in data.trim_start_matches('\u{feff}').lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Ok(entry) = line.parse::<Entry>() else {
            ensure!(
                !line.starts_with("@revoked"),
                "Cannot read a revoked key in this file."
            );
            skipped += 1;
            continue;
        };
        let fingerprint = entry.public_key().fingerprint(HashAlg::Sha256).to_string();
        if let Some(marker) = entry.marker() {
            if *marker == Marker::Revoked {
                revoked.insert(fingerprint);
            }
            skipped += 1;
            continue;
        }
        let HostPatterns::Patterns(patterns) = entry.host_patterns() else {
            skipped += 1;
            continue;
        };
        // Never turn a negated or wildcard rule into an unconditional trust decision.
        let Some(hosts) = patterns
            .iter()
            .map(|p| endpoint(p))
            .collect::<Option<Vec<_>>>()
        else {
            skipped += 1;
            continue;
        };
        for host in hosts {
            let key = (host.address.to_ascii_lowercase(), host.port);
            if let Some(&i) = index.get(&key) {
                let existing: &mut KnownHost = &mut entries[i];
                if existing.fingerprint != fingerprint {
                    // Multiple keys for one endpoint are ambiguous. Do not pick by file order.
                    existing.fingerprint.clear();
                }
                skipped += 1;
            } else {
                index.insert(key, entries.len());
                entries.push(KnownHost {
                    endpoint: host,
                    fingerprint: fingerprint.clone(),
                });
            }
        }
    }
    let before = entries.len();
    entries.retain(|e| !e.fingerprint.is_empty() && !revoked.contains(&e.fingerprint));
    skipped += before - entries.len();
    ensure!(
        !entries.is_empty(),
        "No unambiguous host keys found. Choose an OpenSSH known_hosts file with plain hostnames or addresses."
    );
    Ok(KnownHostsImport { entries, skipped })
}

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAILgHJoURLdfUlpiJYXgtZQflro6zJg9dPRG8KlYyPjgS";
    const OTHER: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIFR7AcCt4d5qdZDWVbLUsdnrRRgOQOTQJniwthq4rY6s";

    #[test]
    fn known_hosts_handles_ports_aliases_ipv6_and_openssh_fingerprints() {
        let input = format!(
            "# sample\r\n  demo.test,127.0.0.1\t{KEY} comment\r\n[::1]:2222 {KEY}\nDEMO.test {KEY}\n[demo.test]:2022 {OTHER}"
        );
        let data = known_hosts(input.as_bytes()).unwrap();
        assert_eq!(data.entries.len(), 4);
        assert_eq!(data.skipped, 1);
        assert_eq!(
            data.entries[0].fingerprint,
            "SHA256:5/WwBVULnXp2huJDe5Hah3EjU6UJ91TidrNLgifo6Po"
        );
        assert_eq!(data.entries[1].endpoint.port, 22);
        assert_eq!(data.entries[2].endpoint.to_string(), "[::1]:2222");
        assert_eq!(data.entries[3].endpoint.port, 2022);
    }

    #[test]
    fn known_hosts_never_trusts_ambiguous_or_revoked_entries() {
        let input = format!(
            "a {KEY}\nA {OTHER}\n*.test {KEY}\n!host,alias {KEY}\n@cert-authority host {KEY}\n[host]:0 {KEY}\n|1|salt|hash {KEY}\nb {KEY}\n@revoked * {KEY}\nbroken\nc {OTHER}"
        );
        let data = known_hosts(input.as_bytes()).unwrap();
        assert_eq!(data.entries.len(), 1);
        assert_eq!(data.entries[0].endpoint.address, "c");
        assert!(known_hosts("bad data".as_bytes()).is_err());
    }
}
