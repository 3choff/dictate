//! Device-specific setup progress; deliberately excluded from preference backups.
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SetupProgress {
    pub step: usize,
    pub completed: bool,
    pub skipped_test: bool,
}

fn path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(super::settings::get_settings_path(app)?.with_file_name("onboarding.json"))
}

pub fn initialize(app: &AppHandle) -> Result<SetupProgress, String> {
    let file = path(app)?;
    if file.exists() {
        return serde_json::from_slice(&std::fs::read(file).map_err(|e| e.to_string())?)
            .map_err(|e| format!("Could not read setup progress: {e}"));
    }
    // Must be called before startup loads defaults/migrates settings.
    let progress = initial_progress(super::settings::get_settings_path(app)?.exists());
    super::settings::write_json(&file, &serde_json::to_value(&progress).map_err(|e| e.to_string())?)?;
    Ok(progress)
}

fn initial_progress(existing: bool) -> SetupProgress {
    // Keep the original page IDs 0–4 so interrupted setups still resume.
    SetupProgress { step: 5, completed: existing, skipped_test: false }
}

pub(super) fn reset_progress(app: &AppHandle) -> Result<(), String> {
    super::settings::write_json(&path(app)?, &serde_json::to_value(initial_progress(false)).map_err(|e| e.to_string())?)
}

pub(super) fn complete_after_import(app: &AppHandle) -> Result<(), String> {
    let progress = SetupProgress { step: 7, completed: true, skipped_test: true };
    super::settings::write_json(&path(app)?, &serde_json::to_value(progress).map_err(|e| e.to_string())?)
}

#[tauri::command]
pub fn onboarding_status(app: AppHandle) -> Result<SetupProgress, String> { initialize(&app) }

#[tauri::command]
pub fn save_onboarding_progress(app: AppHandle, window: tauri::WebviewWindow, step: usize, completed: bool, skipped_test: bool, suspended: Option<bool>) -> Result<(), String> {
    if window.label() != "settings" || step > 7 { return Err("Invalid setup progress".into()); }
    if (completed || !suspended.unwrap_or(false)) && app.state::<super::backup::ConfigurationActivity>().0.load(std::sync::atomic::Ordering::SeqCst) {
        return Err("Finish dictation or rewriting before changing setup steps.".into());
    }
    let progress = SetupProgress { step, completed, skipped_test };
    super::settings::write_json(&path(&app)?, &serde_json::to_value(progress).map_err(|e| e.to_string())?)
}

#[tauri::command]
pub fn onboarding_accessibility(window: tauri::WebviewWindow, request: bool) -> Result<bool, String> {
    if window.label() != "settings" { return Err("Open Settings to check permissions".into()); }
    #[cfg(target_os = "macos")]
    {
        if request { let _ = crate::services::macos::ensure_accessibility(); }
        Ok(crate::services::macos::accessibility_trusted())
    }
    #[cfg(not(target_os = "macos"))]
    { let _ = request; Ok(true) }
}

/// Activate Dictate's real recorder while leaving the practice field focused.
#[tauri::command]
pub fn onboarding_record(app: AppHandle, window: tauri::WebviewWindow, action: String) -> Result<(), String> {
    use tauri::Emitter;
    if window.label() != "settings" { return Err("Open setup to practice dictation".into()); }
    let event = match action.as_str() { "start" => "start-recording", "stop" => "stop-recording", _ => return Err("Invalid recording action".into()) };
    let main = app.get_webview_window("main").ok_or("Recorder is not ready")?;
    main.emit(event, ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_settings_skip_automatic_setup() { assert!(initial_progress(true).completed); assert!(!initial_progress(false).completed); }
    #[test]
    fn progress_resumes_without_completing_device_checks() {
        let saved = SetupProgress { step: 3, completed: false, skipped_test: false };
        let restored: SetupProgress = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(restored.step, 3); assert!(!restored.completed); assert!(!restored.skipped_test);
    }
}

/// Open only the OS microphone privacy page; no arbitrary external target.
#[tauri::command]
pub fn onboarding_microphone_settings(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "settings" { return Err("Open setup to manage permissions".into()); }
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("/usr/bin/open").arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone").spawn();
    #[cfg(target_os = "windows")]
    let result = std::process::Command::new("explorer.exe").arg("ms-settings:privacy-microphone").spawn();
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return Err("Allow microphone access in your system privacy settings.".into());
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    result.map(|_| ()).map_err(|_| "Could not open microphone permissions.".into())
}
