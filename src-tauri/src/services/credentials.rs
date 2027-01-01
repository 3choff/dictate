//! Provider credentials never travel in ordinary settings or request payloads.
use std::collections::HashMap;
#[cfg(target_os = "macos")]
#[path = "credentials/macos.rs"]
mod platform;
#[cfg(not(target_os = "macos"))]
#[path = "credentials/native.rs"]
mod platform;
#[cfg(any(target_os = "macos", test))]
#[path = "credentials/vault.rs"]
mod vault;

// Keep retired Inception names readable for existing secure vaults and migration.
// They are no longer selectable models or active HTTP endpoints.
pub const PROVIDERS: &[&str] = &[
    "groq", "sambanova", "fireworks", "gemini", "mistral", "deepgram",
    "cartesia", "elevenlabs", "cerebras", "nvidia", "inception", "crisperwhisper",
];
const SERVICE: &str = "com.3choff.dictate.api-keys";


pub fn provider(service: &str) -> Result<&str, String> {
    let name = match service {
        "gemini-live" | "gemini-transcribe" | "gemini-transcribe-live-1" |
        "gemini-flash-lite" | "gemini-helium" => "gemini",
        "inception-mercury-3" => "inception",
        "voxtral" => "mistral",
        other => other,
    };
    if PROVIDERS.contains(&name) { Ok(name) } else { Err("Unknown API key provider".into()) }
}

pub fn get(service: &str) -> Result<Option<String>, String> {
    platform::get(provider(service)?)
}

pub fn required(service: &str) -> Result<String, String> {
    let key = get(service)?;
    if service == "crisperwhisper" { return Ok(key.unwrap_or_else(|| "none".into())); }
    key.filter(|key| !key.is_empty()).ok_or_else(|| format!("No API key is saved for {}. Add it in Settings.", provider(service).unwrap_or(service)))
}

pub fn status() -> Result<HashMap<String, bool>, String> {
    platform::status()
}

pub fn set(service: &str, value: Option<&str>) -> Result<(), String> {
    let name = provider(service)?;
    let value = value.map(str::trim);
    if value.is_some_and(|value| value.is_empty() || value.len() > 4096) {
        return Err("Enter an API key between 1 and 4096 characters.".into());
    }
    platform::set(name, value)
}

/// A retry after an interrupted migration must not overwrite a newer saved key.
pub fn migrate(settings: &mut serde_json::Value) -> Result<bool, String> {
    migrate_with(settings, |name, value| {
        if get(name)?.is_none() { set(name, Some(value))?; }
        Ok(())
    })
}

fn migrate_with(
    settings: &mut serde_json::Value,
    mut ensure_stored: impl FnMut(&str, &str) -> Result<(), String>,
) -> Result<bool, String> {
    let object = settings.as_object_mut().ok_or("Settings must be a JSON object")?;
    let mut fields = Vec::new();
    for name in PROVIDERS {
        let field = format!("{name}_api_key");
        if let Some(value) = object.get(&field) {
            let value = value.as_str().ok_or("Invalid legacy API key field")?;
            if !value.trim().is_empty() { ensure_stored(name, value)?; }
            fields.push(field);
        }
    }
    let changed = !fields.is_empty();
    // No in-memory or on-disk removal until every credential is stored.
    for field in fields { object.remove(&field); }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_models_use_the_correct_credential() {
        for model in ["gemini-live", "gemini-transcribe-live-1", "gemini-helium"] {
            assert_eq!(provider(model).unwrap(), "gemini");
        }
        assert_eq!(provider("inception-mercury-3").unwrap(), "inception");
        assert_eq!(provider("voxtral").unwrap(), "mistral");
        assert!(provider("unknown").is_err());
    }

    #[test]
    fn failed_migration_keeps_all_plaintext_fields_for_retry() {
        let original = serde_json::json!({"groq_api_key": "test-one", "gemini_api_key": "test-two", "dark_mode_enabled": true});
        let mut settings = original.clone();
        let result = migrate_with(&mut settings, |name, _| {
            if name == "gemini" { Err("Store unavailable".into()) } else { Ok(()) }
        });
        assert!(result.is_err());
        assert_eq!(settings, original);
    }

    #[test]
    fn successful_migration_removes_only_credentials() {
        let mut settings = serde_json::json!({"groq_api_key": "test", "gemini_api_key": "", "prompts": {"custom": "keep"}});
        let mut saved = Vec::new();
        assert!(migrate_with(&mut settings, |name, value| {
            saved.push((name.to_owned(), value.to_owned()));
            Ok(())
        }).unwrap());
        assert_eq!(saved, vec![("groq".into(), "test".into())]);
        assert_eq!(settings, serde_json::json!({"prompts": {"custom": "keep"}}));
        assert!(!migrate_with(&mut settings, |_, _| panic!("Already migrated")).unwrap());
    }
}
