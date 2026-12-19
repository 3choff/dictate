//! Windows retains separate native entries (the OS limits each credential blob's size).
use super::{PROVIDERS, SERVICE};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use zeroize::Zeroizing;
static CACHE: LazyLock<Mutex<HashMap<String, Option<Zeroizing<String>>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

#[cfg(windows)]
fn entry(name: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, name).map_err(|_| "Could not access Windows Credential Manager".into())
}
#[cfg(windows)]
fn read(name: &str) -> Result<Option<String>, String> {
    match entry(name)?.get_password() {
        Ok(value) => Ok(Some(value)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err(format!("Could not read the {name} API key. Unlock the system credential store and retry.")),
    }
}
#[cfg(not(windows))]
fn read(_: &str) -> Result<Option<String>, String> {
    Err("Secure API key storage is supported on macOS and Windows.".into())
}
pub(super) fn get(name: &str) -> Result<Option<String>, String> {
    let mut cache = CACHE.lock().map_err(|_| "Credential storage is busy")?;
    if let Some(value) = cache.get(name) { return Ok(value.as_ref().map(|v| v.to_string())); }
    let value = read(name)?;
    cache.insert(name.into(), value.clone().map(Zeroizing::new));
    Ok(value)
}
pub(super) fn status() -> Result<HashMap<String, bool>, String> {
    let cache = CACHE.lock().map_err(|_| "Credential storage is busy")?;
    PROVIDERS.iter().map(|name| {
        if let Some(value) = cache.get(*name) { return Ok(((*name).into(), value.is_some())); }
        #[cfg(windows)]
        let exists = match entry(name)?.get_attributes() {
            Ok(_) => true,
            Err(keyring::Error::NoEntry) => false,
            Err(_) => return Err("Could not inspect Windows Credential Manager".into()),
        };
        #[cfg(not(windows))]
        let exists = { let _ = SERVICE; read(name)?.is_some() };
        Ok(((*name).into(), exists))
    }).collect()
}
pub(super) fn set(name: &str, value: Option<&str>) -> Result<(), String> {
    let mut cache = CACHE.lock().map_err(|_| "Credential storage is busy")?;
    #[cfg(windows)]
    {
        cache.remove(name);
        let entry = entry(name)?;
        match value {
            Some(key) => {
                entry.set_password(key).map_err(|_| "Could not securely save the API key")?;
                if read(name)?.as_deref() != Some(key) { return Err("Could not verify the saved API key".into()); }
            }
            None => match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => (),
                Err(_) => return Err("Could not delete the API key".into()),
            },
        }
        cache.insert(name.into(), value.map(|v| Zeroizing::new(v.to_owned())));
        Ok(())
    }
    #[cfg(not(windows))]
    { let _ = (&mut cache, name, value); Err("Secure API key storage is supported on macOS and Windows.".into()) }
}
