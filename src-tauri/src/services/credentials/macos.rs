use super::vault::{Backend, Inventory, Store, ACCOUNT};
use super::{PROVIDERS, SERVICE};
use core_foundation::data::CFData;
use security_framework::item::{
    update_item, ItemAddOptions, ItemAddValue, ItemClass, ItemSearchOptions,
    ItemUpdateOptions, ItemUpdateValue, Limit, Location, SearchResult,
};
use security_framework::os::macos::keychain::{SecKeychain, SecPreferencesDomain};
use std::collections::HashMap;
use std::sync::Mutex;
use zeroize::Zeroizing;

const METADATA_PREFIX: &str = "dictate-vault-v1:";
static STORE: Mutex<Store<Keychain>> = Mutex::new(Store::new(Keychain));
struct Keychain;
fn failure() -> String {
    "Could not access Dictate's API keys. Unlock or allow access to the login Keychain and retry.".into()
}
fn query(account: Option<&str>) -> Result<ItemSearchOptions, String> {
    let keychain = SecKeychain::default_for_domain(SecPreferencesDomain::User).map_err(|_| failure())?;
    let mut query = ItemSearchOptions::new();
    query.class(ItemClass::generic_password()).service(SERVICE).keychains(&[keychain]);
    if let Some(account) = account { query.account(account); }
    Ok(query)
}
impl Backend for Keychain {
    fn inventory(&self) -> Result<Inventory, String> {
        let mut query = query(None)?;
        // Only attributes: never request password data to populate Settings.
        query.load_attributes(true).load_data(false).load_refs(false).limit(Limit::All);
        let items = match query.search() {
            Ok(items) => items,
            Err(error) if error.code() == -25300 => Vec::new(), // errSecItemNotFound
            Err(_) => return Err(failure()),
        };
        let mut inventory = Inventory { vault: None, legacy: Vec::new() };
        for item in items {
            let attrs = item.simplify_dict().ok_or_else(failure)?;
            let Some(account) = attrs.get("acct") else { return Err(failure()); };
            if account == ACCOUNT {
                let names: Vec<String> = attrs.get("icmt")
                    .and_then(|s| s.strip_prefix(METADATA_PREFIX))
                    .and_then(|s| serde_json::from_str(s).ok())
                    .ok_or("Invalid API key vault metadata. Existing keys have not been changed.")?;
                if names.iter().any(|n| !PROVIDERS.contains(&n.as_str())) {
                    return Err("Invalid API key vault metadata".into());
                }
                inventory.vault = Some(names);
            } else if PROVIDERS.contains(&account.as_str()) {
                inventory.legacy.push(account.clone());
            }
        }
        Ok(inventory)
    }
    fn read(&self, account: &str) -> Result<Zeroizing<Vec<u8>>, String> {
        let mut query = query(Some(account))?;
        query.load_data(true).limit(Limit::Max(1));
        let mut items = query.search().map_err(|_| failure())?;
        match items.pop() {
            Some(SearchResult::Data(data)) => Ok(Zeroizing::new(data)),
            _ => Err(failure()),
        }
    }
    fn write(&self, data: &[u8], names: &[String], exists: bool) -> Result<(), String> {
        let comment = format!("{METADATA_PREFIX}{}", serde_json::to_string(names).map_err(|_| failure())?);
        if exists {
            // Update in place: do not delete/recreate the item and discard Always Allow.
            let mut update = ItemUpdateOptions::new();
            update.set_value(ItemUpdateValue::Data(CFData::from_buffer(data)))
                .set_comment(&comment);
            update_item(&query(Some(ACCOUNT))?, &update).map_err(|_| failure())?;
        } else {
            let keychain = SecKeychain::default_for_domain(SecPreferencesDomain::User).map_err(|_| failure())?;
            let mut add = ItemAddOptions::new(ItemAddValue::Data {
                class: ItemClass::generic_password(), data: CFData::from_buffer(data),
            });
            // Use the normal login Keychain ACL. Never grant access to all apps.
            add.set_account_name(ACCOUNT).set_service(SERVICE).set_label("Dictate API keys")
                .set_comment(&comment).set_location(Location::FileKeychain(keychain));
            add.add().map_err(|_| failure())?;
        }
        Ok(())
    }
    fn delete_legacy(&self, account: &str) -> Result<(), String> {
        // Attribute-only deletion avoids an unnecessary read of the old password.
        match query(Some(account))?.delete() {
            Ok(()) => Ok(()),
            Err(error) if error.code() == -25300 => Ok(()),
            Err(_) => Err(failure()),
        }
    }
}

pub(super) fn get(name: &str) -> Result<Option<String>, String> {
    STORE.lock().map_err(|_| "Credential storage is busy")?.get(name)
}
pub(super) fn status() -> Result<HashMap<String, bool>, String> {
    STORE.lock().map_err(|_| "Credential storage is busy")?.status()
}
pub(super) fn set(name: &str, value: Option<&str>) -> Result<(), String> {
    STORE.lock().map_err(|_| "Credential storage is busy")?.set(name, value)
}
