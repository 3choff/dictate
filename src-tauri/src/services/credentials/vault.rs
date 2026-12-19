//! One protected secret, with non-secret provider names available without unlocking it.
use super::PROVIDERS;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use zeroize::Zeroizing;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Vault {
    version: u8,
    keys: BTreeMap<String, Zeroizing<String>>,
}
impl Vault {
    fn empty() -> Self { Self { version: 1, keys: BTreeMap::new() } }
    fn decode(data: &[u8]) -> Result<Self, String> {
        let vault: Self = serde_json::from_slice(data).map_err(|_| "Could not decode the API key vault")?;
        if vault.version != 1 || vault.keys.iter().any(|(name, key)| {
            !PROVIDERS.contains(&name.as_str()) || key.is_empty() || key.len() > 4096
        }) { return Err("Invalid API key vault. Existing credentials have not been changed.".into()); }
        Ok(vault)
    }
    fn names(&self) -> Vec<String> { self.keys.keys().cloned().collect() }
}

pub(super) struct Inventory {
    pub vault: Option<Vec<String>>,
    pub legacy: Vec<String>,
}

pub(super) trait Backend {
    fn inventory(&self) -> Result<Inventory, String>;
    fn read(&self, account: &str) -> Result<Zeroizing<Vec<u8>>, String>;
    // Updates data and provider-name metadata together, preserving the item's access controls.
    fn write(&self, data: &[u8], names: &[String], exists: bool) -> Result<(), String>;
    fn delete_legacy(&self, account: &str) -> Result<(), String>;
}
pub(super) const ACCOUNT: &str = "provider-vault-v1";
pub(super) struct Store<B> {
    backend: B,
    cached: Option<Vault>,
    exists: bool,
}
impl<B: Backend> Store<B> {
    pub const fn new(backend: B) -> Self { Self { backend, cached: None, exists: false } }

    pub fn status(&self) -> Result<HashMap<String, bool>, String> {
        let names = match &self.cached {
            Some(vault) => vault.names(),
            None => { let items = self.backend.inventory()?; items.vault.unwrap_or(items.legacy) }
        };
        Ok(PROVIDERS.iter().map(|name| ((*name).into(), names.iter().any(|n| n == name))).collect())
    }

    fn persist(&self, vault: &Vault, exists: bool) -> Result<(), String> {
        let data = Zeroizing::new(serde_json::to_vec(vault).map_err(|_| "Could not encode API keys")?);
        self.backend.write(&data, &vault.names(), exists)?;
        let verified = Vault::decode(&self.backend.read(ACCOUNT)?)?;
        if &verified != vault { return Err("Could not verify the saved API key vault".into()); }
        Ok(())
    }

    fn unlock(&mut self) -> Result<(), String> {
        if self.cached.is_some() { return Ok(()); }
        let inventory = self.backend.inventory()?;
        let exists = inventory.vault.is_some();
        let vault = if exists {
            Vault::decode(&self.backend.read(ACCOUNT)?)?
        } else {
            let mut vault = Vault::empty();
            for name in &inventory.legacy {
                let data = self.backend.read(name)?;
                let key = std::str::from_utf8(&data).map_err(|_| "Invalid legacy API key")?;
                if key.is_empty() || key.len() > 4096 { return Err("Invalid legacy API key".into()); }
                vault.keys.insert(name.clone(), Zeroizing::new(key.to_owned()));
            }
            if !inventory.legacy.is_empty() { self.persist(&vault, false)?; }
            vault
        };
        self.exists = exists || !inventory.legacy.is_empty();
        self.cached = Some(vault);
        // The verified vault is authoritative. Never merge leftovers back into it, even
        // after a provider is deleted. No old secret is deleted before verification.
        if self.exists {
            for name in &inventory.legacy {
                if self.backend.delete_legacy(name).is_err() {
                    eprintln!("[Credentials] Legacy credential cleanup deferred until next launch");
                }
            }
        }
        Ok(())
    }

    pub fn get(&mut self, name: &str) -> Result<Option<String>, String> {
        self.unlock()?;
        Ok(self.cached.as_ref().and_then(|v| v.keys.get(name)).map(|key| key.to_string()))
    }

    pub fn set(&mut self, name: &str, value: Option<&str>) -> Result<(), String> {
        self.unlock()?;
        let mut updated = self.cached.as_ref().expect("unlocked vault").clone();
        match value {
            Some(key) => { updated.keys.insert(name.into(), Zeroizing::new(key.into())); }
            None => { updated.keys.remove(name); }
        }
        if self.exists && self.cached.as_ref() == Some(&updated) { return Ok(()); }
        if let Err(error) = self.persist(&updated, self.exists) {
            // A write may have succeeded while verification was denied. Reload on retry.
            self.cached = None;
            return Err(error);
        }
        self.exists = true; // Retain an empty vault as a migration tombstone.
        self.cached = Some(updated);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    #[derive(Default)]
    struct Fake {
        data: RefCell<BTreeMap<String, Vec<u8>>>,
        names: RefCell<Option<Vec<String>>>,
        reads: Cell<usize>,
        denied: Cell<bool>,
        corrupt_write: Cell<bool>,
        fail_write: Cell<bool>,
        deleted: RefCell<Vec<String>>,
    }
    impl Backend for Fake {
        fn inventory(&self) -> Result<Inventory, String> {
            Ok(Inventory { vault: self.names.borrow().clone(), legacy: self.data.borrow().keys()
                .filter(|n| PROVIDERS.contains(&n.as_str())).cloned().collect() })
        }
        fn read(&self, account: &str) -> Result<Zeroizing<Vec<u8>>, String> {
            self.reads.set(self.reads.get() + 1);
            if self.denied.get() { return Err("Access denied".into()); }
            self.data.borrow().get(account).cloned().map(Zeroizing::new).ok_or("Missing item".into())
        }
        fn write(&self, data: &[u8], names: &[String], _: bool) -> Result<(), String> {
            if self.fail_write.get() { return Err("Save denied".into()); }
            let data = if self.corrupt_write.get() { b"invalid".to_vec() } else { data.to_vec() };
            self.data.borrow_mut().insert(ACCOUNT.into(), data);
            *self.names.borrow_mut() = Some(names.to_vec());
            Ok(())
        }
        fn delete_legacy(&self, name: &str) -> Result<(), String> {
            self.deleted.borrow_mut().push(name.into());
            self.data.borrow_mut().remove(name);
            Ok(())
        }
    }
    fn legacy() -> Store<Fake> {
        let backend = Fake::default();
        backend.data.borrow_mut().insert("gemini".into(), b"test-gemini".to_vec());
        backend.data.borrow_mut().insert("groq".into(), b"test-groq".to_vec());
        Store::new(backend)
    }
    #[test]
    fn status_never_unlocks_and_all_providers_share_one_session_cache() {
        let mut store = legacy();
        assert!(store.status().unwrap()["gemini"]);
        assert_eq!(store.backend.reads.get(), 0);
        assert_eq!(store.get("gemini").unwrap().as_deref(), Some("test-gemini"));
        assert_eq!(store.backend.deleted.borrow().len(), 2);
        let reads = store.backend.reads.get();
        assert_eq!(store.get("groq").unwrap().as_deref(), Some("test-groq"));
        store.status().unwrap();
        assert_eq!(store.backend.reads.get(), reads);
        store.cached = None; // Simulate another launch: only one protected read.
        store.get("groq").unwrap();
        store.get("gemini").unwrap();
        assert_eq!(store.backend.reads.get(), reads + 1);
    }
    #[test]
    fn denied_unlock_can_retry_without_losing_old_keys() {
        let mut store = legacy();
        store.backend.denied.set(true);
        assert!(store.get("gemini").is_err());
        assert!(store.cached.is_none());
        assert!(store.backend.deleted.borrow().is_empty());
        store.backend.denied.set(false);
        assert!(store.get("gemini").unwrap().is_some());
    }
    #[test]
    fn failed_verification_never_deletes_legacy_credentials() {
        let mut store = legacy();
        store.backend.corrupt_write.set(true);
        assert!(store.get("gemini").is_err());
        assert!(store.cached.is_none());
        assert!(store.backend.deleted.borrow().is_empty());
    }
    #[test]
    fn failed_save_reloads_the_last_verified_vault_and_can_retry() {
        let mut store = legacy();
        store.get("gemini").unwrap();
        store.backend.fail_write.set(true);
        assert!(store.set("gemini", Some("replacement")).is_err());
        assert!(store.cached.is_none());
        assert_eq!(store.get("gemini").unwrap().as_deref(), Some("test-gemini"));
        store.backend.fail_write.set(false);
        store.set("gemini", Some("replacement")).unwrap();
        assert_eq!(store.get("gemini").unwrap().as_deref(), Some("replacement"));
    }
    #[test]
    fn denied_vault_access_does_not_become_a_cached_missing_key() {
        let mut store = legacy();
        store.get("gemini").unwrap();
        store.cached = None;
        store.backend.denied.set(true);
        assert!(store.status().unwrap()["gemini"]);
        assert!(store.get("gemini").is_err());
        assert!(store.cached.is_none());
        store.backend.denied.set(false);
        assert_eq!(store.get("gemini").unwrap().as_deref(), Some("test-gemini"));
    }
    #[test]
    fn updates_and_deletes_refresh_cache_without_resurrecting_legacy_keys() {
        let mut store = legacy();
        store.set("gemini", Some("replacement")).unwrap();
        assert_eq!(store.get("gemini").unwrap().as_deref(), Some("replacement"));
        store.set("gemini", None).unwrap();
        store.backend.data.borrow_mut().insert("gemini".into(), b"stale".to_vec());
        store.cached = None;
        assert!(!store.status().unwrap()["gemini"]);
        assert!(store.get("gemini").unwrap().is_none());
        store.set("groq", None).unwrap();
        store.cached = None;
        assert!(store.get("groq").unwrap().is_none());
        assert!(store.backend.names.borrow().as_ref().unwrap().is_empty());
    }
}
