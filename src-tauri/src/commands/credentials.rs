use tauri::{AppHandle, Emitter};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use crate::services::credentials;
use zeroize::Zeroizing;

fn settings_window(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label() == "settings" { Ok(()) } else { Err("API keys can only be changed in Settings.".into()) }
}

#[tauri::command]
pub async fn save_api_key(app: AppHandle, window: tauri::WebviewWindow, provider: String, key: String) -> Result<(), String> {
    settings_window(&window)?;
    let key = Zeroizing::new(key);
    tauri::async_runtime::spawn_blocking(move || {
        super::settings::migrate_settings(&app)?;
        credentials::set(&provider, Some(&key))?;
        let _ = app.emit("credentials-changed", ());
        Ok(())
    }).await.map_err(|_| "Could not save the API key".to_string())?
}

#[tauri::command]
pub async fn delete_api_key(app: AppHandle, window: tauri::WebviewWindow, provider: String) -> Result<bool, String> {
    settings_window(&window)?;
    credentials::provider(&provider)?;
    tauri::async_runtime::spawn_blocking(move || {
        if !app.dialog().message(format!("Delete the saved {provider} API key? This removes it from Dictate's system credential storage."))
            .title("Delete API key").parent(&window)
            .buttons(MessageDialogButtons::OkCancelCustom("Delete".into(), "Cancel".into())).blocking_show() {
            return Ok(false);
        }
        super::settings::migrate_settings(&app)?;
        credentials::set(&provider, None)?;
        let _ = app.emit("credentials-changed", ());
        Ok(true)
    }).await.map_err(|_| "Could not delete the API key".to_string())?
}

#[tauri::command]
pub async fn credential_status(app: AppHandle) -> Result<std::collections::HashMap<String, bool>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        super::settings::migrate_settings(&app)?;
        credentials::status()
    }).await.map_err(|_| "Could not read credential status".to_string())?
}

/// Dedicated Settings-only read. Secrets are never included in ordinary settings or events.
#[tauri::command]
pub async fn get_saved_api_keys(app: AppHandle, window: tauri::WebviewWindow) -> Result<std::collections::HashMap<String, String>, String> {
    settings_window(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        super::settings::migrate_settings(&app)?;
        let mut keys = std::collections::HashMap::new();
        for provider in credentials::PROVIDERS {
            if let Some(key) = credentials::get(provider)? { keys.insert((*provider).to_owned(), key); }
        }
        Ok(keys)
    }).await.map_err(|_| "Could not load saved API keys".to_string())?
}
