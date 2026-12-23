use super::*;

const DOMAIN: &[u8] = b"terust:mcp:jev";

/// Only the encrypted credential lives in device-local desktop preferences.
/// Absence of this entry means no permission to send queries to TypeSafe.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JevSettings {
    sealed: Vec<u8>,
    pub cache: bool,
}

impl Vault {
    pub fn jev_settings(&self) -> Result<Option<JevSettings>> {
        #[derive(Deserialize)]
        struct Preferences {
            mcp_jev: Option<JevSettings>,
        }
        let Some(json) = self.desktop_preferences()? else {
            return Ok(None);
        };
        Ok(serde_json::from_str::<Preferences>(&json)?.mcp_jev)
    }

    pub fn seal_jev_key(&self, key: &str, cache: bool) -> Result<JevSettings> {
        ensure!(
            (1..=512).contains(&key.len()) && key.bytes().all(|c| c.is_ascii_graphic()),
            "Invalid TypeSafe API key"
        );
        let db = self.db()?;
        let sealed = self.encryption.seal_secret(&db, key, DOMAIN)?;
        Ok(JevSettings { sealed, cache })
    }

    pub fn open_jev_key(&self, settings: &JevSettings) -> Result<Zeroizing<String>> {
        let db = self.db()?;
        self.encryption
            .open_secret(&db, settings.sealed.clone(), DOMAIN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jev_is_opt_in_and_the_key_is_bound_to_its_purpose() -> Result<()> {
        let vault = Vault::open(std::path::Path::new(":memory:"))?;
        assert!(vault.jev_settings()?.is_none());
        vault.save_desktop_preferences(r#"{"session_logs":true}"#)?;
        assert!(vault.jev_settings()?.is_none());
        assert!(vault.seal_jev_key("bad\nkey", false).is_err());
        let settings = vault.seal_jev_key("test-credential", true)?;
        let json = serde_json::json!({"mcp_jev":settings}).to_string();
        assert!(!json.contains("test-credential"));
        vault.save_desktop_preferences(&json)?;
        let mut saved = vault.jev_settings()?.unwrap();
        assert_eq!(saved, settings);
        assert_eq!(vault.open_jev_key(&saved)?.as_str(), "test-credential");
        saved.sealed[0] ^= 1;
        assert!(vault.open_jev_key(&saved).is_err());
        vault.save_desktop_preferences("{}")?;
        assert!(vault.jev_settings()?.is_none());
        Ok(())
    }
}
