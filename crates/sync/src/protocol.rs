use super::{crypto::*, merge};
use anyhow::{Context, Result, bail, ensure};
use reqwest::{
    Url,
    blocking::{Client, Response},
    redirect::Policy,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Read,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use terust_vault::sync::Snapshot;

#[derive(Serialize, Deserialize, Clone)]
pub struct Roster {
    pub credentials: bool,
    pub devices: BTreeMap<String, Envelope>,
    pub recovery: Envelope,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Header {
    pub v: u8,
    pub rev: u64,
    pub prev: String,
    pub root: String,
    pub generation: u64,
    pub owner: String,
    pub cert: String,
    pub roster: String,
    pub grant: String,
    pub writer: String,
    pub digest: String,
    pub delta: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Packet {
    pub header: String,
    proof: String,
    #[serde(default)]
    blob: String,
    #[serde(default)]
    patch: String,
}
impl Header {
    pub fn initial(
        root: &Identity,
        device: &Identity,
        credentials: bool,
        key: &Key,
    ) -> Result<Self> {
        let mut h = Self {
            v: 1,
            rev: 0,
            prev: String::new(),
            root: root.id(),
            generation: 0,
            owner: String::new(),
            cert: String::new(),
            roster: String::new(),
            grant: String::new(),
            writer: String::new(),
            digest: String::new(),
            delta: String::new(),
        };
        h.reset(root, device, credentials, key)?;
        Ok(h)
    }
    pub fn reset(
        &mut self,
        root: &Identity,
        device: &Identity,
        credentials: bool,
        key: &Key,
    ) -> Result<()> {
        ensure!(root.id() == self.root, "Wrong recovery key");
        self.generation += 1;
        self.owner = device.id();
        self.cert = root.sign(&format!("owner-v1|{}|{}", self.generation, self.owner));
        self.authorize(
            device,
            &Roster {
                credentials,
                devices: BTreeMap::from([(
                    device.id(),
                    wrap(&self.root, &device.id(), &device.recipient(), key)?,
                )]),
                recovery: wrap(&self.root, &self.root, &root.recipient(), key)?,
            },
        )
    }
    pub fn authorize(&mut self, device: &Identity, roster: &Roster) -> Result<()> {
        ensure!(device.id() == self.owner, "Requires management device");
        self.roster = serde_json::to_string(roster)?;
        self.grant = device.sign(&format!("roster-v1|{}|{}", self.root, self.roster));
        Ok(())
    }
    pub fn members(&self) -> Result<Roster> {
        Ok(serde_json::from_str(&self.roster)?)
    }
    pub fn key(&self, device: &Identity) -> Result<Key> {
        let roster = self.members()?;
        let env = if device.id() == self.root {
            &roster.recovery
        } else {
            roster
                .devices
                .get(&device.id())
                .context("Device not authorized")?
        };
        device.unlock(&self.root, env)
    }
    fn aad(&self, kind: &str) -> String {
        format!(
            "terust-v1|{}|{}|{}|{}|{}|{}",
            self.root,
            self.rev,
            self.prev,
            self.writer,
            hash(&self.roster),
            kind
        )
    }
    pub fn commit(
        &mut self,
        device: &Identity,
        prev: &str,
        key: &Key,
        new: &Snapshot,
        old: Option<&Snapshot>,
    ) -> Result<Packet> {
        self.prev = prev.to_owned();
        self.rev += 1;
        self.writer = device.id();
        let blob = encrypt(key, &self.aad("full"), new)?;
        let patch = if let Some(base) = old {
            let delta =
                encrypt(key, &self.aad("patch"), &merge::diff(base, new)).unwrap_or_default();
            if delta.len() < blob.len() {
                delta
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        self.digest = hash(&blob);
        self.delta = hash(&patch);
        let header = serde_json::to_string(self)?;
        let proof = device.sign(&format!("head-v1|{header}"));
        Ok(Packet {
            header,
            proof,
            blob,
            patch,
        })
    }
}
impl Packet {
    pub fn verify(&self, root: &str) -> Result<Header> {
        let h: Header = serde_json::from_str(&self.header)?;
        ensure!(
            h.v == 1 && h.root == root && h.rev > 0,
            "Unexpected Vault or protocol"
        );
        verify(
            root,
            &format!("owner-v1|{}|{}", h.generation, h.owner),
            &h.cert,
        )?;
        verify(
            &h.owner,
            &format!("roster-v1|{}|{}", h.root, h.roster),
            &h.grant,
        )?;
        let m = h.members()?;
        ensure!(
            m.devices.contains_key(&h.writer)
                && m.devices.contains_key(&h.owner)
                && m.devices.len() <= 32
                && m.devices
                    .keys()
                    .all(|id| decode(id).is_ok_and(|v| v.len() == 32)),
            "Unknown signer"
        );
        verify(&h.writer, &format!("head-v1|{}", self.header), &self.proof)?;
        Ok(h)
    }
    pub fn records(
        &self,
        h: &Header,
        device: &Identity,
        prev: &str,
        base: &Snapshot,
    ) -> Result<Snapshot> {
        let key = h.key(device)?;
        if !self.patch.is_empty() {
            ensure!(
                h.prev == prev && !prev.is_empty() && hash(&self.patch) == h.delta,
                "Wrong delta"
            );
            Ok(merge::apply(
                base.clone(),
                decrypt(&key, &h.aad("patch"), &self.patch)?,
            ))
        } else {
            ensure!(hash(&self.blob) == h.digest, "Wrong snapshot");
            decrypt(&key, &h.aad("full"), &self.blob)
        }
    }
}
pub fn endpoint(server: &str) -> Result<String> {
    let url = Url::parse(server)?;
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && url.path() == "/"
            && (url.scheme() == "https"
                || (url.scheme() == "http" && url.host_str() == Some("127.0.0.1"))),
        "Expected HTTPS server origin"
    );
    Ok(url.origin().ascii_serialization())
}
pub struct Api {
    url: String,
    client: Client,
}

#[derive(Debug)]
pub(crate) struct ConcurrentUpdate;

impl std::fmt::Display for ConcurrentUpdate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Concurrent update. Sync again.")
    }
}
impl std::error::Error for ConcurrentUpdate {}

impl Api {
    pub fn new(server: &str) -> Result<Self> {
        Ok(Self {
            url: format!("{}/v1/vault", endpoint(server)?),
            client: Client::builder()
                .redirect(Policy::none())
                .timeout(Duration::from_secs(25))
                .build()?,
        })
    }
    fn body(r: Response) -> Result<Vec<u8>> {
        match r.status().as_u16() {
            200 | 201 => {}
            409 => return Err(ConcurrentUpdate.into()),
            403 => bail!("Access denied. Check authorization, setup invitation and system time."),
            404 => bail!("Vault not initialized or wrong server"),
            n => bail!("Sync server HTTP {n}"),
        }
        let mut bytes = vec![];
        r.take(1600001).read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 1600000, "Oversized response");
        Ok(bytes)
    }
    pub fn fetch(&self, id: &Identity, root: &str, after: &str) -> Result<Packet> {
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)?
            .as_secs()
            .to_string();
        let proof = id.sign(&format!("read-v1|/v1/vault|{ts}|{root}"));
        let r = self
            .client
            .get(&self.url)
            .header("X-Device", id.id())
            .header("X-Time", ts)
            .header("X-Proof", proof)
            .header("X-After", after)
            .send()?;
        Ok(serde_json::from_slice(&Self::body(r)?)?)
    }
    pub fn put(&self, p: &Packet, setup: Option<&str>) -> Result<()> {
        let mut req = self
            .client
            .put(&self.url)
            .header("Content-Type", "application/json");
        if let Some(token) = setup {
            req = req.header("X-Setup", token);
        }
        let response = Self::body(req.body(serde_json::to_vec(p)?).send()?)?;
        let ack: serde_json::Value = serde_json::from_slice(&response)?;
        ensure!(ack["head"] == hash(&p.header), "Commit not acknowledged");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifies_recipient_signatures_and_tamper_detection() -> Result<()> {
        let root = Identity::new();
        let writer = Identity::new();
        let key = zeroize::Zeroizing::new(rand::random());
        let mut h = Header::initial(&root, &writer, true, &key)?;
        let data = Snapshot::new();
        let mut p = h.commit(&writer, "", &key, &data, None)?;
        assert!(p.verify(&Identity::new().id()).is_err());
        let verified = p.verify(&root.id())?;
        assert!(p.records(&verified, &Identity::new(), "", &data).is_err());
        assert!(p.records(&verified, &root, "", &data)?.is_empty());
        p.blob.push('a');
        assert!(p.records(&verified, &writer, "", &data).is_err());
        p.header.push(' ');
        assert!(p.verify(&root.id()).is_err());
        Ok(())
    }
    #[test]
    fn origins_cannot_leak_codes_in_urls() {
        for url in [
            "http://example.org",
            "https://a@b.example",
            "https://example.org/?secret",
            "https://example.org/path",
        ] {
            assert!(endpoint(url).is_err());
        }
    }
}
