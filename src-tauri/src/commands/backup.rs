use std::{collections::HashSet, io::Read};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
use super::settings::{self, Settings};

const FORMAT: &str = "dictate-settings";
const LIMIT: u64 = 16 * 1024 * 1024;

#[derive(Default)]
pub struct ConfigurationActivity(pub std::sync::atomic::AtomicBool, pub std::sync::atomic::AtomicBool);

#[derive(Clone, serde::Serialize)]
pub struct SetupRecordingState { pub busy: bool, pub recording: bool }

#[tauri::command]
pub fn get_setup_recording_state(app: AppHandle) -> SetupRecordingState {
    let state = app.state::<ConfigurationActivity>();
    SetupRecordingState { busy: state.0.load(std::sync::atomic::Ordering::SeqCst), recording: state.1.load(std::sync::atomic::Ordering::SeqCst) }
}

#[tauri::command]
pub fn set_configuration_activity(app: AppHandle, window: tauri::WebviewWindow, busy: bool, recording: bool) -> Result<(), String> {
    if window.label() != "main" { return Err("Only the main window can report recording activity.".into()); }
    app.state::<ConfigurationActivity>().0.store(busy, std::sync::atomic::Ordering::SeqCst);
    app.state::<ConfigurationActivity>().1.store(recording, std::sync::atomic::Ordering::SeqCst);
    if let Some(settings) = app.get_webview_window("settings") { let _ = settings.emit("setup-recording-state", SetupRecordingState { busy, recording }); }
    Ok(())
}

fn require_idle(app: &AppHandle) -> Result<(), String> {
    if app.state::<ConfigurationActivity>().0.load(std::sync::atomic::Ordering::SeqCst) {
        Err("Finish dictation or rewriting before importing or resetting settings.".into())
    } else { Ok(()) }
}

fn require_settings(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label() == "settings" { Ok(()) } else { Err("Open Settings to manage backups.".into()) }
}

pub fn preferences(settings: &Settings) -> serde_json::Value {
    let mut value = serde_json::to_value(settings).expect("Settings are serializable");
    value.as_object_mut().unwrap().remove("credentials");
    value
}

pub fn validate(settings: &Settings) -> Result<(), String> {
    if !["groq", "sambanova", "fireworks", "gemini", "gemini-transcribe", "gemini-live",
        "gemini-transcribe-live-1", "mistral", "deepgram", "cartesia", "elevenlabs", "voxtral",
        "crisperwhisper"].contains(&settings.api_service.as_str()) {
        return Err("The transcription model in these settings is unsupported.".into());
    }
    if !["groq", "sambanova", "fireworks", "gemini-flash-lite", "gemini-helium",
        "mistral", "inception", "inception-mercury-3"].contains(&settings.rewrite_provider.as_str()) {
        return Err("The rewrite model in these settings is unsupported.".into());
    }
    if !["typing", "clipboard", "live_composition"].contains(&settings.insertion_mode.as_str())
        || (!cfg!(target_os = "macos") && settings.insertion_mode == "live_composition") {
        return Err("This text insertion mode is unavailable on this platform.".into());
    }
    if !["grammar_correction", "structured", "professional", "polite", "casual", "custom"].contains(&settings.rewrite_mode.as_str()) {
        return Err("Unsupported rewrite mode.".into());
    }
    let languages = ["en", "it", "es", "fr", "de", "pt", "ja", "nl", "zh", "ru"];
    if !languages.contains(&settings.app_language.as_str()) ||
        !(languages.contains(&settings.transcription_language.as_str()) || settings.transcription_language == "multilingual") {
        return Err("Unsupported language.".into());
    }
    if !settings.word_correction_threshold.is_finite() || !(0.0..=1.0).contains(&settings.word_correction_threshold) {
        return Err("Word correction threshold must be between 0 and 1.".into());
    }
    if settings.custom_words.len() > 10000 || settings.custom_words.iter().any(|word| word.len() > 1000) ||
        settings.custom_rewrite_prompt.len() > 100000 || settings.prompts.values().any(|prompt| prompt.len() > 100000) {
        return Err("Custom words or prompts exceed the supported size.".into());
    }
    if settings.dictionary_replacements.len() > 1000 || settings.dictionary_replacements.iter().any(|r|
        r.wrong.trim().is_empty() || r.right.trim().is_empty() || r.wrong.len() > 1000 || r.right.len() > 1000 ||
        r.wrong.chars().any(char::is_control) || r.right.chars().any(char::is_control)) {
        return Err("Dictionary replacements must contain nonempty terms of at most 1000 bytes.".into());
    }
    let shortcuts = &settings.keyboard_shortcuts;
    let values = [&shortcuts.toggle_recording, &shortcuts.toggle_debug, &shortcuts.toggle_view,
        &shortcuts.rewrite, &shortcuts.toggle_settings, &shortcuts.close_app];
    let mut seen = HashSet::new();
    for (index, value) in values.iter().enumerate() {
        if value.as_str() == "Fn" && cfg!(target_os = "macos") && index == 0 { continue; }
        let shortcut: tauri_plugin_global_shortcut::Shortcut = value.parse()
            .map_err(|_| "A keyboard shortcut is invalid on this platform.")?;
        if !seen.insert(shortcut.id()) { return Err("Two actions use the same keyboard shortcut.".into()); }
    }
    Ok(())
}

pub fn parse_backup(bytes: &[u8], platform: &str) -> Result<(Settings, Vec<String>), String> {
    if bytes.len() as u64 > LIMIT { return Err("The backup is larger than 16 MB.".into()); }
    let root: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| "The file is not valid settings JSON.")?;
    if root.get("format").and_then(|v| v.as_str()) != Some(FORMAT) ||
        root.get("version").and_then(|v| v.as_u64()) != Some(1) {
        return Err("Unsupported settings backup format or version.".into());
    }
    let value = root.get("settings").filter(|v| v.is_object()).ok_or("The backup has no settings object.")?;
    let known = preferences(&Settings::default());
    if value.as_object().unwrap().keys().any(|name| known.get(name).is_none()) {
        return Err("This backup contains unsupported fields or API keys. Import a settings-only Dictate backup.".into());
    }
    if let Some(style) = value.get("visualization_style") {
        if !["bars", "glowing_wave", "glowing_wave_1", "glowing_wave_3", "glowing_wave_4"].contains(&style.as_str().unwrap_or("")) {
            return Err("Unsupported audio visualization.".into());
        }
    }
    // A versioned export contains every preference. Missing fields are likely
    // a damaged file, rather than a request to silently reset preferences.
    if known.as_object().unwrap().keys().any(|name| name != "dictionary_replacements" && value.get(name).is_none()) {
        return Err("The settings backup is incomplete.".into());
    }
    let mut settings: Settings = serde_json::from_value(value.clone()).map_err(|_| "A setting has an invalid type or value.")?;
    let mut notes = Vec::new();
    let different_platform = root.get("platform").and_then(|v| v.as_str()) != Some(platform);
    if different_platform {
        settings.main_window_position = None;
        notes.push("Window position will be centered for this device.".into());
        if platform != "macos" && settings.insertion_mode == "live_composition" {
            settings.insertion_mode = "typing".into();
            notes.push("Live composition is macOS-only; Typing will be selected.".into());
        }
        if platform != "macos" && settings.keyboard_shortcuts.toggle_recording == "Fn" {
            settings.keyboard_shortcuts.toggle_recording = Settings::default().keyboard_shortcuts.toggle_recording;
            notes.push("Fn will be replaced with the default recording shortcut.".into());
        }
    }
    validate(&settings)?;
    Ok((settings, notes))
}

async fn confirm(app: &AppHandle, window: &tauri::WebviewWindow, title: &str, message: String, action: &str) -> Result<bool, String> {
    let dialog = app.dialog().message(message).title(title).parent(window)
        .buttons(MessageDialogButtons::OkCancelCustom(action.into(), "Cancel".into()));
    tauri::async_runtime::spawn_blocking(move || dialog.blocking_show()).await.map_err(|_| "Could not show confirmation.".into())
}

#[tauri::command]
pub async fn export_settings(app: AppHandle, window: tauri::WebviewWindow) -> Result<bool, String> {
    require_settings(&window)?;
    let settings = settings::get_settings_sync(&app)?;
    let dialog = app.dialog().file().set_parent(&window).add_filter("JSON settings", &["json"])
        .set_title("Export settings").set_file_name("Dictate-settings.json");
    let path = tauri::async_runtime::spawn_blocking(move || dialog.blocking_save_file()).await
        .map_err(|_| "Could not open the save dialog.")?;
    let Some(path) = path else { return Ok(false); };
    let path = path.into_path().map_err(|_| "Choose a local file.")?;
    let active = settings::get_settings_path(&app)?;
    if path == active || (path.canonicalize().ok().is_some() && path.canonicalize().ok() == active.canonicalize().ok()) { return Err("Choose a backup file outside Dictate's active settings file.".into()); }
    let backup = serde_json::json!({
        "format": FORMAT, "version": 1, "platform": std::env::consts::OS,
        "app_version": app.package_info().version.to_string(), "settings": preferences(&settings),
    });
    if serde_json::to_vec_pretty(&backup).map_err(|_| "Could not serialize backup.")?.len() as u64 > LIMIT {
        return Err("The settings backup exceeds the supported size of 16 MB.".into());
    }
    settings::write_json(&path, &backup)?;
    Ok(true)
}

#[tauri::command]
pub async fn import_settings(app: AppHandle, window: tauri::WebviewWindow) -> Result<Option<Vec<String>>, String> {
    require_settings(&window)?;
    require_idle(&app)?;
    let dialog = app.dialog().file().set_parent(&window).add_filter("JSON settings", &["json"]).set_title("Import settings");
    let path = tauri::async_runtime::spawn_blocking(move || dialog.blocking_pick_file()).await
        .map_err(|_| "Could not open the file dialog.")?;
    let Some(path) = path else { return Ok(None); };
    let path = path.into_path().map_err(|_| "Choose a local file.")?;
    let mut bytes = Vec::new();
    std::fs::File::open(path).map_err(|_| "Could not open the backup.")?.take(LIMIT + 1)
        .read_to_end(&mut bytes).map_err(|_| "Could not read the backup.")?;
    let (settings, mut notes) = parse_backup(&bytes, std::env::consts::OS)?;
    let mut settings = settings;
    normalize_position(&app, &mut settings, &mut notes)?;
    let message = format!("Replace your preferences, models, custom prompts, dictionary and shortcuts with this backup? Saved API keys remain on this device.\n\n{}", notes.join("\n"));
    if !confirm(&app, &window, "Import settings", message, "Import").await? { return Ok(None); }
    replace(&app, settings).await?;
    super::onboarding::complete_after_import(&app)?;
    Ok(Some(notes))
}

#[tauri::command]
pub async fn reset_settings(app: AppHandle, window: tauri::WebviewWindow) -> Result<bool, String> {
    require_settings(&window)?;
    require_idle(&app)?;
    if !confirm(&app, &window, "Reset settings",
        "Restore all preferences, models, prompts, dictionary and shortcuts to defaults? Launch at login will be turned off. Saved API keys, system permissions and the installed Dictate Live input method will be kept.".into(), "Reset").await? { return Ok(false); }
    replace(&app, Settings::default()).await?;
    super::onboarding::reset_progress(&app)?;
    Ok(true)
}

fn normalize_position(app: &AppHandle, settings: &mut Settings, notes: &mut Vec<String>) -> Result<(), String> {
    if let Some(position) = &settings.main_window_position {
        let visible = app.available_monitors().map_err(|_| "Could not check connected displays.")?.iter().any(|monitor| {
            let origin = monitor.position();
            let size = monitor.size();
            position.x >= origin.x && position.y >= origin.y &&
            (position.x as i64 + 165) < origin.x as i64 + size.width as i64 &&
            (position.y as i64 + 90) < origin.y as i64 + size.height as i64
        });
        if !visible {
            settings.main_window_position = None;
            notes.push("The saved window position is off-screen and will be centered.".into());
        }
    }
    Ok(())
}

/// Preserve credentials and reconcile OS effects before notifying windows.
async fn replace(app: &AppHandle, next: Settings) -> Result<(), String> {
    require_idle(app)?;
    validate(&next)?;
    let old = settings::get_settings_sync(app)?;
    let old_login = settings::get_autostart_enabled(app.clone()).await?;
    settings::update_autostart(app, next.autostart_enabled).await?;
    if let Err(error) = settings::save_settings_internal(app, next.clone(), false).await {
        let _ = settings::update_autostart(app, old_login).await;
        return Err(error);
    }
    let apply = async {
        settings::reregister_shortcuts(app.clone()).await?;
        settings::apply_theme(app.clone(), if next.dark_mode_enabled { "dark" } else { "light" }.into()).await?;
        apply_geometry(app, &next).await?;
        Ok::<(), String>(())
    }.await;
    if let Err(error) = apply {
        let restored = settings::save_settings_internal(app, old.clone(), false).await;
        let _ = settings::update_autostart(app, old_login).await;
        let _ = settings::reregister_shortcuts(app.clone()).await;
        let _ = settings::apply_theme(app.clone(), if old.dark_mode_enabled { "dark" } else { "light" }.into()).await;
        let _ = apply_geometry(app, &old).await;
        let _ = app.emit("settings-changed", ());
        if restored.is_err() {
            return Err(format!("{error} The previous settings file could not be restored; retry the operation."));
        }
        return Err(error);
    }
    let _ = app.emit("settings-replaced", ());
    let _ = app.emit("settings-changed", ());
    Ok(())
}

async fn apply_geometry(app: &AppHandle, settings: &Settings) -> Result<(), String> {
        if let Some(window) = app.get_webview_window("main") {
            let (width, height) = if settings.compact_mode {
                (settings::COMPACT_MAIN_WINDOW_WIDTH, settings::COMPACT_MAIN_WINDOW_HEIGHT)
            } else { (145.0, 90.0) };
            settings::resize_main_window_centered(&window, width, height).await?;
            if let Some(position) = &settings.main_window_position {
                window.set_position(tauri::PhysicalPosition::new(position.x, position.y)).map_err(|e| e.to_string())?;
            } else { window.center().map_err(|e| e.to_string())?; }
        }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backup(settings: &Settings) -> serde_json::Value {
        serde_json::json!({"format": FORMAT, "version": 1, "platform": std::env::consts::OS, "settings": preferences(settings)})
    }
    fn parse(value: &serde_json::Value) -> Result<(Settings, Vec<String>), String> {
        parse_backup(&serde_json::to_vec(value).unwrap(), std::env::consts::OS)
    }

    #[test]
    fn backup_roundtrip_preserves_custom_configuration_without_credentials() {
        let mut settings = Settings::default();
        settings.credentials.insert("gemini".into(), true);
        settings.custom_rewrite_prompt = "A custom instruction".into();
        settings.custom_words = vec!["Dictate".into()];
        settings.compact_mode = true;
        let value = backup(&settings);
        assert!(value["settings"].get("credentials").is_none());
        assert!(value["settings"].get("gemini_api_key").is_none());
        let (restored, _) = parse(&value).unwrap();
        assert_eq!(preferences(&restored), preferences(&settings));
        assert!(restored.credentials.is_empty());
    }

    #[test]
    fn import_rejects_invalid_or_incomplete_backups() {
        let valid = backup(&Settings::default());
        for bytes in [b"invalid".as_slice(), b"[]", b"{}"] { assert!(parse_backup(bytes, std::env::consts::OS).is_err()); }
        let mut version = valid.clone(); version["version"] = 99.into(); assert!(parse(&version).is_err());
        let mut secret = valid.clone(); secret["settings"]["gemini_api_key"] = "must-not-import".into(); assert!(parse(&secret).is_err());
        let mut missing = valid.clone(); missing["settings"].as_object_mut().unwrap().remove("api_service"); assert!(parse(&missing).is_err());
        let mut unknown = valid.clone(); unknown["settings"]["api_service"] = "unknown".into(); assert!(parse(&unknown).is_err());
        let mut threshold = valid.clone(); threshold["settings"]["word_correction_threshold"] = 2.into(); assert!(parse(&threshold).is_err());
        let mut types = valid.clone(); types["settings"]["dark_mode_enabled"] = "true".into(); assert!(parse(&types).is_err());
        let mut style = valid.clone(); style["settings"]["visualization_style"] = "unknown".into(); assert!(parse(&style).is_err());
        let mut duplicates = valid.clone();
        duplicates["settings"]["keyboard_shortcuts"]["rewrite"] = duplicates["settings"]["keyboard_shortcuts"]["toggle_recording"].clone();
        assert!(parse(&duplicates).is_err());
        assert!(parse_backup(&vec![b' '; LIMIT as usize + 1], std::env::consts::OS).is_err());
    }

    #[test]
    fn windows_import_normalizes_mac_only_preferences() {
        let mut value = backup(&Settings::default());
        value["platform"] = "macos".into();
        value["settings"]["insertion_mode"] = "live_composition".into();
        value["settings"]["keyboard_shortcuts"]["toggle_recording"] = "Fn".into();
        let (restored, notes) = parse_backup(&serde_json::to_vec(&value).unwrap(), "windows").unwrap();
        assert_eq!(restored.insertion_mode, "typing");
        assert_ne!(restored.keyboard_shortcuts.toggle_recording, "Fn");
        assert!(restored.main_window_position.is_none());
        assert!(!notes.is_empty());
    }
}

#[cfg(test)]
mod dictionary_backup_tests {
    use super::*;
    #[test]
    fn old_backups_default_to_no_replacements_and_new_rules_round_trip() {
        let mut settings = Settings::default();
        let mut value = preferences(&settings);
        value.as_object_mut().unwrap().remove("dictionary_replacements");
        let old = serde_json::json!({ "format": FORMAT, "version": 1, "platform": std::env::consts::OS, "settings": value });
        assert!(parse_backup(&serde_json::to_vec(&old).unwrap(), std::env::consts::OS).unwrap().0.dictionary_replacements.is_empty());
        settings.dictionary_replacements = vec![crate::services::dictionary::Replacement { wrong: "handee".into(), right: "Handy".into() }];
        let new = serde_json::json!({ "format": FORMAT, "version": 1, "platform": std::env::consts::OS, "settings": preferences(&settings) });
        assert_eq!(parse_backup(&serde_json::to_vec(&new).unwrap(), std::env::consts::OS).unwrap().0.dictionary_replacements, settings.dictionary_replacements);
        settings.dictionary_replacements[0].wrong.clear();
        assert!(validate(&settings).is_err());
    }
}
