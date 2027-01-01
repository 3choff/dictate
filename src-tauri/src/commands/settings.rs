use tauri::{AppHandle, Manager, Emitter};
use tauri::State;
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use std::sync::Mutex;
use std::fs;
use std::path::PathBuf;
use std::collections::HashMap;
use serde::{Deserialize, Serialize};

/// The destination that supplied a caret during the current recording session.
#[derive(Default)]
pub struct OverlayCaretState(pub Mutex<Option<i32>>);

#[derive(Default)]
pub struct FrontendReadyState(pub Mutex<HashMap<String, tokio::sync::watch::Sender<bool>>>);

pub async fn wait_for_frontend(app: &AppHandle, label: &str) -> Result<(), String> {
    let mut ready = {
        let state = app.state::<FrontendReadyState>();
        let mut windows = state.0.lock().map_err(|_| "Window readiness lock poisoned")?;
        windows.entry(label.into()).or_insert_with(|| tokio::sync::watch::channel(false).0).subscribe()
    };
    ready.wait_for(|ready| *ready).await.map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn frontend_ready(app: AppHandle, window: tauri::WebviewWindow) -> Result<(), String> {
    let state = app.state::<FrontendReadyState>();
    let mut windows = state.0.lock().map_err(|_| "Window readiness lock poisoned")?;
    windows.entry(window.label().into())
        .or_insert_with(|| tokio::sync::watch::channel(false).0).send_replace(true);
    Ok(())
}

#[tauri::command]
pub async fn present_tray_menu(window: tauri::WebviewWindow, preload: Option<bool>) -> Result<bool, String> {
    if window.label() != "tray_menu" { return Err("Invalid menu window".into()); }
    let was_visible = window.is_visible().map_err(|error| error.to_string())?;
    #[cfg(target_os = "macos")]
    if preload == Some(false) && !was_visible {
        // A focus loss or outside click dismissed the menu during warm-up.
        return Ok(false);
    }
    show_prepared_window(&window, preload == Some(true)).await?;
    let visible = window.is_visible().map_err(|error| error.to_string())?;
    if visible && !was_visible { crate::monitor_app_menu(window); }
    Ok(visible)
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "snake_case")]
pub enum VisualizationStyle {
    // Migrate every previously saved wave selection to the retained renderer.
    #[serde(alias = "glowing_wave_1", alias = "glowing_wave_3", alias = "glowing_wave_4")]
    GlowingWave,
    #[default]
    #[serde(other)]
    Bars,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Settings {
    #[serde(default, skip_deserializing, skip_serializing_if = "HashMap::is_empty")]
    pub credentials: HashMap<String, bool>,
    #[serde(default = "default_prompts")]
    pub prompts: HashMap<String, String>,
    #[serde(default)]
    pub compact_mode: bool,
    #[serde(default)]
    pub visualization_style: VisualizationStyle,
    #[serde(default = "default_api_service", deserialize_with = "deserialize_api_service")]
    pub api_service: String,
    #[serde(default = "default_rewrite_provider", deserialize_with = "deserialize_rewrite_provider")]
    pub rewrite_provider: String,
    #[serde(default = "default_rewrite_mode")]
    pub rewrite_mode: String,
    #[serde(default = "default_insertion_mode")]
    pub insertion_mode: String,
    #[serde(default = "default_transcription_language")]
    pub transcription_language: String,
    #[serde(default = "default_app_language")]
    pub app_language: String,
    #[serde(default = "default_text_formatted")]
    pub text_formatted: bool,
    #[serde(default = "default_smart_transcription_enabled")]
    pub smart_transcription_enabled: bool,
    #[serde(default = "default_voice_commands_enabled")]
    pub voice_commands_enabled: bool,
    #[serde(default = "default_audio_cues_enabled")]
    pub audio_cues_enabled: bool,
    #[serde(default = "default_push_to_talk_enabled")]
    pub push_to_talk_enabled: bool,
    #[serde(default = "default_dark_mode_enabled")]
    pub dark_mode_enabled: bool,
    #[serde(default = "default_keyboard_shortcuts")]
    pub keyboard_shortcuts: KeyboardShortcuts,
    #[serde(default)]
    pub main_window_position: Option<WindowPosition>,
    #[serde(default = "default_start_hidden")]
    pub start_hidden: bool,
    #[serde(default = "default_autostart_enabled")]
    pub autostart_enabled: bool,
    #[serde(default)]
    pub custom_words: Vec<String>,
    #[serde(default)]
    pub dictionary_replacements: Vec<crate::services::dictionary::Replacement>,
    #[serde(default = "default_word_correction_threshold")]
    pub word_correction_threshold: f64,
    #[serde(default = "default_word_correction_enabled")]
    pub word_correction_enabled: bool,
    #[serde(default)]
    pub custom_rewrite_prompt: String,
    #[serde(default = "default_close_to_tray")]
    pub close_to_tray: bool,
    #[serde(default = "default_show_transcript_overlay")]
    pub show_transcript_overlay: bool,
}

#[derive(Clone, Copy)]
pub struct TrayMenuAnchor {
    pub anchor_x: f64,
    pub anchor_y_top: f64,
    pub anchor_y_bottom: f64,
    pub work_left: i32,
    pub work_top: i32,
    pub work_right: i32,
    pub work_bottom: i32,
}

pub struct TrayMenuAnchorState(pub Mutex<Option<TrayMenuAnchor>>);
pub struct TrayMenuSizeState(pub Mutex<Option<(f64, f64)>>);

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct WindowPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct KeyboardShortcuts {
    #[serde(default = "default_toggle_recording")]
    pub toggle_recording: String,
    #[serde(default = "default_toggle_debug")]
    pub toggle_debug: String,
    #[serde(default = "default_toggle_view")]
    pub toggle_view: String,
    #[serde(default = "default_rewrite")]
    pub rewrite: String,
    #[serde(default = "default_toggle_settings")]
    pub toggle_settings: String,
    #[serde(default = "default_close_app")]
    pub close_app: String,
}

fn default_insertion_mode() -> String {
    "typing".to_string()
}

fn default_transcription_language() -> String {
    "multilingual".to_string()
}

fn default_app_language() -> String {
    "en".to_string()
}

fn default_text_formatted() -> bool {
    true  // Default to preserving formatting (matches Electron)
}

fn default_smart_transcription_enabled() -> bool {
    true  // Default to smart mode for Gemini 3.5 Transcribe
}

fn default_voice_commands_enabled() -> bool {
    true  // Default to enabling voice commands (matches Electron)
}

fn default_audio_cues_enabled() -> bool {
    true  // Default to enabling audio feedback (beep/clack sounds)
}

fn default_push_to_talk_enabled() -> bool {
    false  // Default to toggle mode (press once to start, press again to stop)
}

fn default_dark_mode_enabled() -> bool {
    false // Default to light mode
}

fn default_start_hidden() -> bool {
    false // Default to showing window on start
}

fn default_autostart_enabled() -> bool {
    false // Default to not launching on startup
}

fn default_word_correction_threshold() -> f64 {
    0.18 // Default threshold for word correction
}

fn default_word_correction_enabled() -> bool {
    true // Default enabled if they have custom words (initially true for discovery)
}

fn default_shortcut(key: &str) -> String {
    format!("Ctrl+Shift+{}", key)
}

fn default_toggle_recording() -> String {
    default_shortcut("D")
}

fn default_toggle_debug() -> String {
    default_shortcut("L")
}

fn default_toggle_view() -> String {
    default_shortcut("V")
}

fn default_rewrite() -> String {
    default_shortcut("R")
}

fn default_toggle_settings() -> String {
    default_shortcut("S")
}

fn default_close_app() -> String {
    default_shortcut("X")
}

fn default_keyboard_shortcuts() -> KeyboardShortcuts {
    KeyboardShortcuts {
        toggle_recording: default_toggle_recording(),
        toggle_debug: default_toggle_debug(),
        toggle_view: default_toggle_view(),
        rewrite: default_rewrite(),
        toggle_settings: default_toggle_settings(),
        close_app: default_close_app(),
    }
}

fn default_api_service() -> String {
    "groq".to_string()
}

// Retired transcription selections use the default provider on load and import.
fn deserialize_api_service<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let value = String::deserialize(deserializer)?;
    Ok(if value == "sambanova" { default_api_service() } else { value })
}

// Preserve existing selections and backups when retired rewrite options are loaded.
fn deserialize_rewrite_provider<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let value = String::deserialize(deserializer)?;
    Ok(match value.as_str() {
        "gemini-hydrogen" | "gemini-flash" => "gemini-helium".into(),
        "sambanova" | "inception" | "inception-mercury-3" => default_rewrite_provider(),
        "mistral-5-nano" => "mistral".into(),
        _ => value,
    })
}

fn default_rewrite_provider() -> String {
    "gemini-flash-lite".to_string()
}

fn default_rewrite_mode() -> String {
    "grammar_correction".to_string()
}

fn default_prompts() -> HashMap<String, String> {
    let mut prompts = HashMap::new();
    
    // Text rewriting - grammar correction mode
    prompts.insert(
        "grammar_correction".to_string(),
        "Correct the grammar, spelling, and punctuation of the following text. Return only the corrected text without any explanations or additional commentary.".to_string()
    );
    
    // Professional tone
    prompts.insert(
        "professional".to_string(),
        "Rewrite the following text in a professional and formal tone. Maintain the core message while making it suitable for business communication. Return only the rewritten text without any explanations.".to_string()
    );
    
    // Polite tone
    prompts.insert(
        "polite".to_string(),
        "Rewrite the following text in a polite and courteous tone. Make it more respectful and considerate while keeping the original meaning. Return only the rewritten text without any explanations.".to_string()
    );
    
    // Casual tone
    prompts.insert(
        "casual".to_string(),
        "Rewrite the following text in a casual and friendly tone. Make it more conversational and relaxed while maintaining clarity. Return only the rewritten text without any explanations.".to_string()
    );
    
    // Structured reformulation
    prompts.insert(
        "structured".to_string(),
        "Reformulate the following text in a well-organized and structured manner. Improve clarity, flow, and coherence while maintaining all key ideas. Organize thoughts logically and ensure smooth transitions between concepts. Return only the reformulated text without any explanations.".to_string()
    );
    
    prompts
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            credentials: HashMap::new(),
            prompts: default_prompts(),
            compact_mode: false,
            visualization_style: VisualizationStyle::default(),
            api_service: default_api_service(),
            rewrite_provider: default_rewrite_provider(),
            rewrite_mode: default_rewrite_mode(),
            insertion_mode: default_insertion_mode(),
            transcription_language: default_transcription_language(),
            app_language: default_app_language(),
            text_formatted: default_text_formatted(),
            smart_transcription_enabled: default_smart_transcription_enabled(),
            voice_commands_enabled: default_voice_commands_enabled(),
            audio_cues_enabled: default_audio_cues_enabled(),
            push_to_talk_enabled: default_push_to_talk_enabled(),
            dark_mode_enabled: default_dark_mode_enabled(),
            keyboard_shortcuts: default_keyboard_shortcuts(),
            main_window_position: None,
            start_hidden: default_start_hidden(),
            autostart_enabled: default_autostart_enabled(),
            custom_words: Vec::new(),
            dictionary_replacements: Vec::new(),
            word_correction_threshold: default_word_correction_threshold(),
            word_correction_enabled: default_word_correction_enabled(),
            custom_rewrite_prompt: String::new(),
            close_to_tray: default_close_to_tray(),
            show_transcript_overlay: default_show_transcript_overlay(),
        }
    }
}

fn default_show_transcript_overlay() -> bool {
    true
}

fn default_close_to_tray() -> bool {
    true
}

pub(super) fn get_settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| e.to_string())
        .and_then(|path| {
            fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            Ok(path.join("settings.json"))
        })
}

// Serialize read/modify/write operations, including migration and geometry saves.
static SETTINGS_IO: Mutex<()> = Mutex::new(());

pub fn get_settings_sync(app: &AppHandle) -> Result<Settings, String> {
    let _guard = SETTINGS_IO.lock().map_err(|_| "Settings storage is busy")?;
    read_settings(app)
}

fn read_settings(app: &AppHandle) -> Result<Settings, String> {
    let path = get_settings_path(app)?;
    if !path.exists() { return Ok(Settings::default()); }
    let value: serde_json::Value = serde_json::from_slice(&fs::read(&path)
        .map_err(|_| "Could not read settings")?).map_err(|_| "Settings JSON is invalid")?;
    let settings: Settings = serde_json::from_value(value)
        .map_err(|_| "Settings have an invalid format")?;
    Ok(settings)
}

pub(super) fn write_json(path: &std::path::Path, value: &serde_json::Value) -> Result<(), String> {
    use std::io::Write;
    let bytes = serde_json::to_vec_pretty(value).map_err(|_| "Could not serialize settings")?;
    atomicwrites::AtomicFile::new(path, atomicwrites::AllowOverwrite).write(|file| {
        file.write_all(&bytes)?;
        file.sync_all()
    }).map_err(|_| "Could not safely write the settings file".to_string())
}

fn write_settings(path: &std::path::Path, settings: &Settings) -> Result<(), String> {
    let mut value = serde_json::to_value(settings).map_err(|_| "Could not serialize settings")?;
    value.as_object_mut().unwrap().remove("credentials");
    write_json(path, &value)
}

pub(super) fn migrate_settings(app: &AppHandle) -> Result<(), String> {
    let _guard = SETTINGS_IO.lock().map_err(|_| "Settings storage is busy")?;
    let path = get_settings_path(app)?;
    if !path.exists() { return Ok(()); }
    let mut value: serde_json::Value = serde_json::from_slice(&fs::read(&path)
        .map_err(|_| "Could not read settings")?).map_err(|_| "Settings JSON is invalid")?;
    if crate::services::credentials::migrate(&mut value)? {
        // Preserve unrelated fields while removing only legacy credentials.
        write_json(&path, &value)?;
    }
    Ok(())
}

#[tauri::command]
pub async fn get_settings(app: AppHandle) -> Result<Settings, String> {
    tauri::async_runtime::spawn_blocking(move || {
        migrate_settings(&app)?;
        let mut settings = get_settings_sync(&app)?;
        settings.credentials = crate::services::credentials::status()?;
        Ok(settings)
    }).await.map_err(|_| "Could not load settings".to_string())?
}

pub(super) async fn save_settings_internal(app: &AppHandle, settings: Settings, emit_event: bool) -> Result<(), String> {
    {
        // A failed migration prevents all writes to the legacy file.
        migrate_settings(app)?;
        let _guard = SETTINGS_IO.lock().map_err(|_| "Settings storage is busy")?;
        write_settings(&get_settings_path(app)?, &settings)?;
    }
    if emit_event { let _ = app.emit("settings-changed", ()); }
    Ok(())
}

/// Internal changes update only their own fields under the same write lock.
fn edit_settings(app: &AppHandle, edit: impl FnOnce(&mut Settings)) -> Result<(), String> {
    migrate_settings(app)?;
    let _guard = SETTINGS_IO.lock().map_err(|_| "Settings storage is busy")?;
    let mut settings = read_settings(app)?;
    edit(&mut settings);
    write_settings(&get_settings_path(app)?, &settings)
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, mut settings: Settings) -> Result<(), String> {
    super::backup::validate(&settings)?;
    edit_settings(&app, |existing| {
        settings.compact_mode = existing.compact_mode;
        settings.main_window_position = existing.main_window_position.take();
        *existing = settings;
    })?;
    let _ = app.emit("settings-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn open_settings_window(app: AppHandle) -> Result<(), String> {
    if let Some(tray_menu_wnd) = app.get_webview_window("tray_menu") {
        let _ = tray_menu_wnd.hide();
    }

    // Settings window size (sized for tallest section to avoid scrollbars)
    const SETTINGS_WIDTH: f64 = 450.0; // 430px content plus spring headroom
    const SETTINGS_HEIGHT: f64 = 600.0;
    const GAP: f64 = 10.0;
    
    // If settings window already exists, toggle visibility without destroying it
    if let Some(window) = app.get_webview_window("settings") {
        // If currently visible, hide it (toggle off)
        if window.is_visible().map_err(|e| e.to_string())? {
            window.hide().map_err(|e| e.to_string())?;
            return Ok(());
        }

        // Window exists but is hidden: run measurement script and let update_settings_size position and show it
        let _ = window.eval("document.documentElement.classList.add('window-initializing'); window.__measureSettingsSize?.();");
        return Ok(());
    }
    
    // Get main window position and size
    let main_window = app.get_webview_window("main")
        .ok_or("Main window not found")?;
    
    let main_pos = main_window.outer_position().map_err(|e| e.to_string())?;
    let main_size = main_window.outer_size().map_err(|e| e.to_string())?;
    
    // Get monitor and work area
    let monitor = main_window.current_monitor().map_err(|e| e.to_string())?
        .ok_or("No monitor found")?;
    let work_area = monitor.size();
    let monitor_pos = monitor.position();
    let scale_factor = monitor.scale_factor();
    
    // Calculate work area bounds
    let work_x = monitor_pos.x as f64;
    let work_y = monitor_pos.y as f64;
    let work_width = work_area.width as f64;
    let work_height = work_area.height as f64;
    let work_right = work_x + work_width;
    let work_bottom = work_y + work_height;
    
    // Main window bounds
    let main_x = main_pos.x as f64;
    let main_y = main_pos.y as f64;
    let main_width = main_size.width as f64;
    let main_height = main_size.height as f64;

    // Convert logical sizes to physical pixels using monitor scale factor
    let settings_width_px = SETTINGS_WIDTH * scale_factor;
    let gap_px = GAP * scale_factor;
    
    // Cap settings height to available work area (with margin for safety)
    let available_height = work_height - (40.0 * scale_factor); // Leave margin for taskbar/etc
    let actual_settings_height = SETTINGS_HEIGHT.min(available_height / scale_factor);
    let settings_height_px = actual_settings_height * scale_factor;
    
    // Try positions in order of preference: Left, Right, Below, Above
    let position = calculate_settings_position(
        main_x, main_y, main_width, main_height,
        settings_width_px, settings_height_px,
        work_x, work_y, work_right, work_bottom,
        gap_px
    );

    // Create new settings window at calculated position (always fresh, like Electron)
    let settings_window = tauri::WebviewWindowBuilder::new(
        &app,
        "settings",
        tauri::WebviewUrl::App("settings/index.html".into())
    )
    .title("Settings")
    .inner_size(SETTINGS_WIDTH, actual_settings_height)
    .resizable(false)
    .decorations(false)
    // The native window shadow can outline the rectangular host when it is key.
    // The material draws its own rounded edge inside the transparent window.
    .shadow(false)
    .transparent(true)
    .visible(false)  // Hide initially like Electron
    .skip_taskbar(true)
    .always_on_top(true)
    .build()
    .map_err(|e| e.to_string())?;
    // Set position explicitly after creation (more reliable)
    settings_window.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
        x: position.0 as i32,
        y: position.1 as i32,
    })).map_err(|e| e.to_string())?;

    // The initialized page measures all sections after settings and fonts load.

    Ok(())
}

fn calculate_settings_position(
    main_x: f64, main_y: f64, main_width: f64, main_height: f64,
    settings_width: f64, settings_height: f64,
    work_x: f64, work_y: f64, work_right: f64, work_bottom: f64,
    gap: f64
) -> (f64, f64) {
    let min_x = work_x + gap;
    let max_x = work_right - settings_width - gap;
    let min_y = work_y + gap;
    let max_y = work_bottom - settings_height - gap;
    
    // Helper to clamp values
    let clamp = |value: f64, min: f64, max: f64| -> f64 {
        if max < min { return min; }
        value.max(min).min(max)
    };
    
    // Try left of main window (preferred)
    let left_x = main_x - settings_width - gap;
    // Check both left edge AND right edge fit on screen
    if left_x >= min_x {
        let y = clamp(main_y, min_y, max_y);
        return (left_x, y);
    }
    
    // Try right of main window
    let mut right_x = main_x + main_width + gap;
    // Compensate for OS/window visual shadow so the perceived gap matches LEFT
    let shadow_comp = gap.min(10.0); // cap compensation to avoid overshooting
    right_x -= shadow_comp;
    // Check both left edge AND right edge fit on screen
    if right_x <= max_x {
        let y = clamp(main_y, min_y, max_y);
        return (right_x, y);
    }
    
    // Try below main window
    let mut below_y = main_y + main_height + gap;
    // Compensate for OS/window visual shadow similar to RIGHT case
    below_y -= shadow_comp;
    // Check both top edge AND bottom edge fit on screen
    if below_y <= max_y {
        let x = clamp(main_x, min_x, max_x);
        let y = clamp(below_y, min_y, max_y);
        return (x, y);
    }
    
    // Try above main window
    let above_y = main_y - settings_height - gap;
    // Check both top edge AND bottom edge fit on screen
    if above_y >= min_y {
        let x = clamp(main_x, min_x, max_x);
        let y = clamp(above_y, min_y, max_y);
        return (x, y);
    }
    
    // Fallback: clamp to work area (ensure fully visible)
    let fallback_x = clamp(main_x, min_x, max_x);
    let fallback_y = clamp(main_y, min_y, max_y);
    (fallback_x, fallback_y)
}

use crate::QuitState;

#[tauri::command]
pub async fn exit_app(app: AppHandle, quit_state: tauri::State<'_, QuitState>) -> Result<(), String> {
    // Hide tray menu first
    if let Some(tray_menu_wnd) = app.get_webview_window("tray_menu") {
        let _ = tray_menu_wnd.hide();
    }

    // Set global quit state so close handlers allow the close
    quit_state.0.store(true, std::sync::atomic::Ordering::Relaxed);
    
    // Close all windows gracefully
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.close();
    }
    if let Some(w) = app.get_webview_window("settings") {
        let _ = w.close();
    }
    
    // Force exit after delay to ensure app closes even if windows don't trigger it
    let app_clone = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
        app_clone.exit(0);
    });
    
    Ok(())
}

#[tauri::command]
pub async fn update_settings_size(app: AppHandle, width: f64, height: f64, onboarding: Option<bool>, center: Option<bool>) -> Result<bool, String> {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err("Invalid settings dimensions".into());
    }
    // Safety: if settings window is gone, nothing to do
    let Some(settings_wnd) = app.get_webview_window("settings") else { return Ok(false); };

    // Get main window + monitor for positioning math
    let main_window = app.get_webview_window("main").ok_or("Main window not found")?;
    let main_pos = main_window.outer_position().map_err(|e| e.to_string())?;
    let main_size = main_window.outer_size().map_err(|e| e.to_string())?;
    let monitor = main_window.current_monitor().map_err(|e| e.to_string())?
        .ok_or("No monitor found")?;

    // Work area bounds (physical pixels)
    let work_area = &monitor.work_area().size;
    let monitor_pos = &monitor.work_area().position;
    let work_x = monitor_pos.x as f64;
    let work_y = monitor_pos.y as f64;
    let work_right = work_x + work_area.width as f64;
    let work_bottom = work_y + work_area.height as f64;

    // Main window bounds (physical)
    let main_x = main_pos.x as f64;
    let main_y = main_pos.y as f64;
    let main_width = main_size.width as f64;
    let main_height = main_size.height as f64;

    // Convert logical -> physical for positioning math
    let scale = monitor.scale_factor();
    let width = width.min(work_area.width as f64 / scale);
    let height = height.min((work_area.height as f64 / scale - 20.0).max(1.0));
    let (width, height) = if onboarding.unwrap_or(false) {
        let side = width.min(height);
        (side, side)
    } else { (width, height) };
    let settings_w_px = width * scale;
    let settings_h_px = height * scale;

    // Use same GAP as open_settings_window (10 logical -> scaled)
    let gap_px = 10.0 * scale;

    // Compute new placement
    let (new_x, new_y) = calculate_settings_position(
        main_x, main_y, main_width, main_height,
        settings_w_px, settings_h_px,
        work_x, work_y, work_right, work_bottom,
        gap_px,
    );

    let (new_x, new_y) = if onboarding.unwrap_or(false) {
        (work_x + (work_area.width as f64 - settings_w_px) / 2.0,
         work_y + (work_area.height as f64 - settings_h_px) / 2.0)
    } else { (new_x, new_y) };

    // Apply content size (logical) and move (physical)
    let target_size = tauri::LogicalSize { width, height }.to_physical::<u32>(scale);
    if settings_wnd.inner_size().map_err(|e| e.to_string())? != target_size {
        settings_wnd.set_size(tauri::Size::Logical(tauri::LogicalSize { width, height }))
            .map_err(|e| e.to_string())?;
    }
    // Reposition on reopen, but keep a dragged visible window where it is.
    if center.unwrap_or(false) || !settings_wnd.is_visible().map_err(|e| e.to_string())? {
        settings_wnd
        .set_position(tauri::Position::Physical(tauri::PhysicalPosition {
            x: new_x as i32,
            y: new_y as i32,
        }))
        .map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "macos")]
    if !settings_wnd.is_visible().map_err(|error| error.to_string())? {
        let window = settings_wnd.clone();
        let dark = get_settings_sync(&app)?.dark_mode_enabled;
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || {
            let result = (|| {
                let pointer = window.ns_view().map_err(|error| error.to_string())?;
                let host = unsafe { &*(pointer as *const tauri_nspanel::NSView) };
                if crate::services::macos::window_material_view(host).is_none() {
                    crate::services::macos::apply_window_material(&window, dark, 14.0)?;
                }
                Ok::<(), String>(())
            })();
            let _ = tx.send(result);
        }).map_err(|error| error.to_string())?;
        rx.await.map_err(|error| error.to_string())??;
    }

    // The frontend prepares the initial glass bounds and text opacity while
    // hidden, then presents the window. Resizing a visible window never replays it.
    Ok(!settings_wnd.is_visible().map_err(|error| error.to_string())?)
}

// Shared native warm-up for Settings and both context menu entry points.
async fn show_prepared_window(window: &tauri::WebviewWindow, preload: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        // Order the window in with zero alpha first. AppKit can prepare its active
        // glass appearance without exposing a cold, uncomposited first frame.
        let native_window = window.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        window.run_on_main_thread(move || {
            let result = (|| {
                let pointer = native_window.ns_window().map_err(|error| error.to_string())?;
                let native = unsafe { &*(pointer as *const tauri_nspanel::objc2_app_kit::NSWindow) };
                native.setAlphaValue(if preload { 0.0 } else { 1.0 });
                Ok::<(), String>(())
            })();
            let _ = tx.send(result);
        }).map_err(|error| error.to_string())?;
        rx.await.map_err(|error| error.to_string())??;
    }
    #[cfg(not(target_os = "macos"))]
    if preload { return Ok(()); }
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn present_settings_window(window: tauri::WebviewWindow, preload: Option<bool>) -> Result<(), String> {
    if window.label() != "settings" { return Err("Invalid settings window".into()); }
    show_prepared_window(&window, preload == Some(true)).await
}

const DEFAULT_MAIN_WINDOW_WIDTH: f64 = 145.0;

/// Follow the animated web surface inside its transparent native host.
#[tauri::command]
pub async fn update_main_material_bounds(window: tauri::WebviewWindow, x: f64, y: f64, width: f64, height: f64, radius: f64, shown: Option<bool>) -> Result<(), String> {
    if !["main", "transcript_overlay", "error_overlay", "tray_menu", "settings"].contains(&window.label()) || ![x, y, width, height, radius].iter().all(|v| v.is_finite()) || width <= 0.0 || height <= 0.0 || radius < 0.0 {
        return Err("Invalid main material bounds".into());
    }
    #[cfg(target_os = "macos")]
    {
        let native_window = window.clone();
        let (tx, rx) = tokio::sync::oneshot::channel();
        window.run_on_main_thread(move || {
            use tauri_nspanel::NSView;
            let result = (|| -> Result<(), String> {
                let pointer = native_window.ns_view().map_err(|error| error.to_string())?;
                let host = unsafe { &*(pointer as *const NSView) };
                let effect = crate::services::macos::window_material_view(host)
                    .ok_or("Panel material is not ready")?;
                let mut frame = host.bounds();
                frame.origin.x = x;
                frame.origin.y = if host.isFlipped() { y } else { host.bounds().size.height - y - height };
                frame.size.width = width;
                frame.size.height = height;
                crate::services::macos::update_panel_material_bounds(host, &effect, frame, radius);
                effect.setHidden(shown == Some(false));
                Ok(())
            })();
            let _ = tx.send(result);
        }).map_err(|error| error.to_string())?;
        rx.await.map_err(|error| error.to_string())??;
    }
    Ok(())
}

/// WebKit cursor updates can be skipped by a non-key macOS panel.
#[tauri::command]
pub async fn update_main_cursor(window: tauri::WebviewWindow, pointer: bool) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Cursor updates are restricted to the main window".into());
    }
    #[cfg(target_os = "macos")]
    {
        let native_window = window.clone();
        window.run_on_main_thread(move || {
            use tauri_nspanel::objc2_app_kit::NSWindow;
            if let Ok(raw) = native_window.ns_window() {
                // The WebviewWindow keeps this AppKit window alive on the main thread.
                let native = unsafe { &*(raw as *const NSWindow) };
                crate::services::macos::set_panel_cursor(native, pointer);
            }
        }).map_err(|error| error.to_string())?;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = pointer;
    Ok(())
}

/// Native cursor coordinates for the nonactivating macOS dictation panel.
/// WebKit hover events alone are unreliable while another app is active.
#[tauri::command]
pub fn compact_pointer_position(window: tauri::WebviewWindow) -> Result<Option<tauri::LogicalPosition<f64>>, String> {
    #[cfg(target_os = "macos")]
    {
        if window.label() != "main" || !window.is_visible().map_err(|error| error.to_string())? {
            return Ok(None);
        }
        let cursor = window.cursor_position().map_err(|error| error.to_string())?;
        let origin = window.inner_position().map_err(|error| error.to_string())?;
        let scale = window.scale_factor().map_err(|error| error.to_string())?;
        Ok(Some(tauri::LogicalPosition::new(
            (cursor.x - origin.x as f64) / scale,
            (cursor.y - origin.y as f64) / scale,
        )))
    }
    #[cfg(not(target_os = "macos"))]
    { let _ = window; Ok(None) }
}

const DEFAULT_MAIN_WINDOW_HEIGHT: f64 = 90.0;
// The transparent host is slightly larger than the visible 145x35 pill so its
// spring overshoot is never clipped by the native WebView boundary.
pub const COMPACT_MAIN_WINDOW_WIDTH: f64 = 165.0;
pub const COMPACT_MAIN_WINDOW_HEIGHT: f64 = 43.0;

/// Resize around the current window center when switching compact mode on or off.
pub(super) async fn resize_main_window_centered(
    window: &tauri::WebviewWindow,
    target_width: f64,
    target_height: f64,
) -> Result<(), String> {
    const RESIZE_STEPS: u32 = 8;
    const RESIZE_STEP_DURATION_MS: u64 = 18;

    let start_position = window.outer_position().map_err(|e| e.to_string())?;
    let start_outer_size = window.outer_size().map_err(|e| e.to_string())?;
    let start_inner_size = window.inner_size().map_err(|e| e.to_string())?;
    let scale = window.scale_factor().map_err(|e| e.to_string())?;
    let target_width_px = (target_width * scale).round() as u32;
    let target_height_px = (target_height * scale).round() as u32;
    let horizontal_frame_size = start_outer_size.width.saturating_sub(start_inner_size.width);
    let vertical_frame_size = start_outer_size.height.saturating_sub(start_inner_size.height);

    if start_inner_size.width == target_width_px && start_inner_size.height == target_height_px {
        return Ok(());
    }

    // Store the center doubled so odd physical dimensions retain their half-pixel
    // center through the animation instead of always rounding toward the top-left.
    let center_x_times_two = start_position.x.saturating_mul(2) + start_outer_size.width as i32;
    let center_y_times_two = start_position.y.saturating_mul(2) + start_outer_size.height as i32;
    let rounded_half = |value: i32| {
        if value >= 0 { (value + 1) / 2 } else { (value - 1) / 2 }
    };

    for step in 1..=RESIZE_STEPS {
        let progress = step as f64 / RESIZE_STEPS as f64;
        let eased_progress = 1.0 - (1.0 - progress).powi(3);
        let width = (start_inner_size.width as f64 + (target_width_px as f64 - start_inner_size.width as f64) * eased_progress).round() as u32;
        let height = (start_inner_size.height as f64 + (target_height_px as f64 - start_inner_size.height as f64) * eased_progress).round() as u32;
        let expected_outer_width = width.saturating_add(horizontal_frame_size);
        let expected_outer_height = height.saturating_add(vertical_frame_size);

        // Move first, then resize so mode changes remain centered instead of
        // briefly anchoring to the previous top-left corner.
        window.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
            x: rounded_half(center_x_times_two - expected_outer_width as i32),
            y: rounded_half(center_y_times_two - expected_outer_height as i32),
        })).map_err(|e| e.to_string())?;
        window.set_size(tauri::Size::Physical(tauri::PhysicalSize { width, height }))
            .map_err(|e| e.to_string())?;

        tokio::time::sleep(std::time::Duration::from_millis(RESIZE_STEP_DURATION_MS)).await;
    }

    // Re-read the final native bounds after the last resize to absorb any DPI
    // rounding or platform frame adjustment.
    let final_outer_size = window.outer_size().map_err(|e| e.to_string())?;
    window.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
        x: rounded_half(center_x_times_two - final_outer_size.width as i32),
        y: rounded_half(center_y_times_two - final_outer_size.height as i32),
    })).map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub async fn toggle_compact_mode(app: AppHandle, enabled: bool) -> Result<(), String> {
    // println!("[COMPACT] Toggle called with enabled={}", enabled);
    
    // Get main window
    let main_window = app.get_webview_window("main")
        .ok_or("Main window not found")?;
    
    // Load current settings
    let settings = get_settings_sync(&app)?;
    
    // println!("[COMPACT] Current settings.compact_mode={}", settings.compact_mode);
    
    // Only proceed if state is actually changing
    if settings.compact_mode == enabled {
        // println!("[COMPACT] No change needed, already in target state");
        return Ok(());
    }
    
    // Simple fixed size toggle - like Electron
    if enabled {
        // Keep a fixed transparent host around the pill. The webview morphs its
        // centered compact surface between the handle and pill without resizing.
        resize_main_window_centered(
            &main_window,
            COMPACT_MAIN_WINDOW_WIDTH,
            COMPACT_MAIN_WINDOW_HEIGHT,
        ).await?;
    } else {
        // println!("[COMPACT] Setting normal size: {}x{}", DEFAULT_MAIN_WINDOW_WIDTH, DEFAULT_MAIN_WINDOW_HEIGHT);
        resize_main_window_centered(
            &main_window,
            DEFAULT_MAIN_WINDOW_WIDTH,
            DEFAULT_MAIN_WINDOW_HEIGHT,
        ).await?;
    }
    
    // Save compact mode preference without emitting event (UI is handled by main.js toggleCompactMode)
    edit_settings(&app, |settings| settings.compact_mode = enabled)?;
    
    // println!("[COMPACT] Toggle complete, saved settings");
    
    Ok(())
}

/// Emit toggle-view event to main window (used by settings toggle)
#[tauri::command]
pub async fn emit_toggle_view(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window.emit("toggle-view", ()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn save_window_position(app: AppHandle, x: i32, y: i32) -> Result<(), String> {
    edit_settings(&app, |settings| {
        settings.main_window_position = Some(WindowPosition { x, y });
    })
}

#[tauri::command]
pub async fn get_app_version(app: AppHandle) -> Result<String, String> {
    Ok(app.package_info().version.to_string())
}

#[derive(Default)]
pub struct ReleaseState {
    pub latest: Mutex<Option<String>>, // cached latest stable tag (e.g., "v1.0.0")
}

#[tauri::command]
pub async fn get_latest_release_tag(state: State<'_, ReleaseState>) -> Result<Option<String>, String> {
    // Return cached value if present (per app run)
    if let Some(tag) = state.latest.lock().map_err(|e| e.to_string())?.clone() {
        return Ok(Some(tag));
    }

    // Fetch from GitHub Releases API (stable only)
    let client = reqwest::Client::new();
    let resp = match client
        .get("https://api.github.com/repos/3choff/dictate/releases?per_page=5")
        .header("User-Agent", "dictate-tauri")
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(resp) => resp,
        Err(err) => {
            eprintln!("[settings] Failed to fetch latest release tag: {err}");
            return Ok(None);
        }
    };

    if !resp.status().is_success() {
        return Ok(None); // graceful: no UI disruption
    }

    let releases: serde_json::Value = match resp.json().await {
        Ok(json) => json,
        Err(err) => {
            eprintln!("[settings] Failed to parse releases response: {err}");
            return Ok(None);
        }
    };
    let tag_opt = releases.as_array()
        .and_then(|arr| arr.iter().find(|r| {
            let draft = r.get("draft").and_then(|v| v.as_bool()).unwrap_or(false);
            let pre = r.get("prerelease").and_then(|v| v.as_bool()).unwrap_or(false);
            !draft && !pre
        }))
        .and_then(|r| r.get("tag_name").and_then(|t| t.as_str()).map(|s| s.to_string()));

    if let Some(ref tag) = tag_opt {
        if let Ok(mut lock) = state.latest.lock() {
            *lock = Some(tag.clone());
        }
    }

    Ok(tag_opt)
}

#[tauri::command]
pub async fn reregister_shortcuts(app: AppHandle) -> Result<(), String> {
    // Unregister all existing shortcuts first
    let gs = app.global_shortcut();
    gs.unregister_all()
        .map_err(|e| format!("Failed to unregister shortcuts: {}", e))?;
    
    // Re-register with new shortcuts from settings
    crate::register_shortcuts(&app)
}

#[tauri::command]
pub async fn apply_theme(app: AppHandle, theme: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let main_dark = theme == "dark";
    let script = format!(
        "document.documentElement.setAttribute('data-theme', '{}');",
        theme
    );

    if let Some(main_window) = app.get_webview_window("main") {
        let _ = main_window.eval(&script);
        #[cfg(target_os = "macos")]
        app.run_on_main_thread(move || {
            let _ = crate::services::macos::set_settings_appearance(&main_window, main_dark);
        }).map_err(|error| error.to_string())?;
    }

    if let Some(settings_window) = app.get_webview_window("settings") {
        let _ = settings_window.eval(&script);
        #[cfg(target_os = "macos")]
        {
            let dark = theme == "dark";
            app.run_on_main_thread(move || {
                if let Err(error) = crate::services::macos::set_settings_appearance(&settings_window, dark) {
                    eprintln!("Failed to update Settings material appearance: {}", error);
                }
            }).map_err(|error| error.to_string())?;
        }
    }

    if let Some(tray_menu_window) = app.get_webview_window("tray_menu") {
        let _ = tray_menu_window.eval(&script);
    }

    #[cfg(target_os = "macos")]
    for label in ["tray_menu", "transcript_overlay", "error_overlay"] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.eval(&script);
            let dark = theme == "dark";
            app.run_on_main_thread(move || {
                let _ = crate::services::macos::set_settings_appearance(&window, dark);
            }).map_err(|error| error.to_string())?;
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn tray_menu_ready(_app: AppHandle) -> Result<(), String> {
    Ok(())
}

#[tauri::command]
pub async fn update_tray_menu_size(
    app: AppHandle,
    anchor_state: State<'_, TrayMenuAnchorState>,
    size_state: State<'_, TrayMenuSizeState>,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let Some(tray_menu_wnd) = app.get_webview_window("tray_menu") else {
        return Ok(());
    };

    {
        let mut size_guard = size_state.0.lock().map_err(|_| "TrayMenuSizeState lock poisoned")?;
        *size_guard = Some((width, height));
    }

    let scale = tray_menu_wnd.scale_factor().map_err(|e| e.to_string())?;
    let menu_w_px = width * scale;
    let menu_h_px = height * scale;
    let gap_px = 12.0 * scale;

    tray_menu_wnd
        .set_size(tauri::Size::Logical(tauri::LogicalSize { width, height }))
        .map_err(|e| e.to_string())?;

    let anchor_opt = {
        let guard = anchor_state.0.lock().map_err(|_| "TrayMenuAnchorState lock poisoned")?;
        *guard
    };

    let Some(anchor) = anchor_opt else {
        return Ok(());
    };

    let min_x = anchor.work_left as f64;
    let min_y = anchor.work_top as f64;
    let max_x = (anchor.work_right as f64) - menu_w_px;
    let max_y = (anchor.work_bottom as f64) - menu_h_px;

    let clamp = |value: f64, min: f64, max: f64| -> f64 {
        if max < min {
            return min;
        }
        value.max(min).min(max)
    };

    let mut x = anchor.anchor_x - (menu_w_px / 2.0);
    x = clamp(x, min_x, max_x);

    let y_below = anchor.anchor_y_bottom + gap_px;
    let y_above = anchor.anchor_y_top - menu_h_px - gap_px;

    let mut y = if y_below + menu_h_px <= anchor.work_bottom as f64 {
        y_below
    } else if y_above >= min_y {
        y_above
    } else {
        clamp(anchor.anchor_y_top, min_y, max_y)
    };

    y = clamp(y, min_y, max_y);

    tray_menu_wnd
        .set_position(tauri::Position::Physical(tauri::PhysicalPosition {
            x: x as i32,
            y: y as i32,
        }))
        .map_err(|e| e.to_string())?;

    Ok(())
}

#[tauri::command]
pub async fn toggle_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(tray_menu_wnd) = app.get_webview_window("tray_menu") {
        let _ = tray_menu_wnd.hide();
    }

    if let Some(window) = app.get_webview_window("main") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.hide();
        } else {
            let _ = window.show();
            let _ = window.set_focus();
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn get_autostart_enabled(app: AppHandle) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    { crate::services::login_item::update(&app, None).await }
    #[cfg(not(target_os = "macos"))]
    {
        use tauri_plugin_autostart::ManagerExt;
        app.autolaunch().is_enabled().map_err(|error| error.to_string())
    }
}

#[tauri::command]
pub async fn set_autostart_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    update_autostart(&app, enabled).await?;
    edit_settings(&app, |settings| settings.autostart_enabled = enabled)
}

pub(super) async fn update_autostart(app: &AppHandle, enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    crate::services::login_item::update(&app, Some(enabled)).await?;
    #[cfg(not(target_os = "macos"))]
    {
        use tauri_plugin_autostart::ManagerExt;
        let autostart_manager = app.autolaunch();
        if enabled {
            autostart_manager.enable().map_err(|e| e.to_string())?;
        } else {
            autostart_manager.disable().map_err(|e| e.to_string())?;
        }
    }
    
    Ok(())
}

// ============================================================================
// Transcript Overlay Window Commands
// ============================================================================

#[tauri::command]
pub async fn play_audio_cue(app: AppHandle, cue: String) -> Result<f64, String> {
    #[cfg(target_os = "macos")]
    { crate::services::macos::play_audio_cue(&app, &cue).await }
    #[cfg(not(target_os = "macos"))]
    { let _ = (app, cue); Err("Native audio cues require macOS".into()) }
}

/// Prepare message presentation at startup so showing an error cannot activate
/// the app by creating a new WebView while the user is typing elsewhere.
pub fn prepare_error_overlay(app: &AppHandle) -> Result<(), String> {
    let window = tauri::WebviewWindowBuilder::new(
        app, "error_overlay", tauri::WebviewUrl::App("../overlay/index.html".into()),
    )
    .title("Dictate message")
    .inner_size(504.0, 132.0)
    .resizable(false).decorations(false).shadow(false).transparent(true)
    .visible(false).skip_taskbar(true).always_on_top(true).focusable(false).focused(false)
    .build().map_err(|error| error.to_string())?;
    #[cfg(target_os = "macos")]
    {
        crate::services::macos::configure_dictation_window(&window).map_err(|error| error.to_string())?;
        crate::services::macos::apply_window_material(&window, get_settings_sync(app)?.dark_mode_enabled, 12.0)?;
        let pointer = window.ns_view().map_err(|error| error.to_string())?;
        let host = unsafe { &*(pointer as *const tauri_nspanel::NSView) };
        if let Some(effect) = crate::services::macos::window_material_view(host) {
            effect.setHidden(true);
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn show_error_overlay(app: AppHandle, message: String, duration: u64) -> Result<(), String> {
    let message = crate::services::api_errors::friendly(&message);
    let window = app.get_webview_window("error_overlay").ok_or("Message overlay is unavailable")?;
    wait_for_frontend(&app, "error_overlay").await?;
    let script = format!("window.__showErrorMessage__({}, {});", serde_json::to_string(&message).map_err(|error| error.to_string())?, duration);
    window.eval(&script).map_err(|error| error.to_string())
}

/// Size before showing so a message gets its full height from the first frame.
#[tauri::command]
pub async fn prepare_error_message(app: AppHandle, window: tauri::WebviewWindow, height: f64) -> Result<f64, String> {
    if window.label() != "error_overlay" || !height.is_finite() || height <= 0.0 {
        return Err("Invalid message overlay dimensions".into());
    }
    let main = app.get_webview_window("main").ok_or("Main window is unavailable")?;
    let monitor = main.current_monitor().map_err(|error| error.to_string())?.ok_or("No monitor found")?;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let margin = 8.0 * scale;
    let width = 504.0_f64.min((area.size.width as f64 - margin * 2.0) / scale).max(1.0);
    let height = height.min((area.size.height as f64 - margin * 2.0) / scale).max(1.0);
    let position = main.outer_position().map_err(|error| error.to_string())?;
    let size = main.outer_size().map_err(|error| error.to_string())?;
    let left = area.position.x as f64 + margin;
    let top = area.position.y as f64 + margin;
    let right = area.position.x as f64 + area.size.width as f64 - margin;
    let bottom = area.position.y as f64 + area.size.height as f64 - margin;
    let x = (position.x as f64 + (size.width as f64 - width * scale) / 2.0)
        .clamp(left, (right - width * scale).max(left));
    let below = position.y as f64 + size.height as f64 + 8.0 * scale;
    let above = position.y as f64 - height * scale - 8.0 * scale;
    let y = if below + height * scale <= bottom { below } else { above };
    window.set_size(tauri::LogicalSize::new(width, height)).map_err(|error| error.to_string())?;
    window.set_position(tauri::PhysicalPosition::new(x.round() as i32,
        y.clamp(top, (bottom - height * scale).max(top)).round() as i32)).map_err(|error| error.to_string())?;
    Ok(height)
}

#[tauri::command]
pub async fn set_error_overlay_visible(window: tauri::WebviewWindow, visible: bool) -> Result<(), String> {
    if window.label() != "error_overlay" { return Err("Invalid message window".into()); }
    if !visible { return window.hide().map_err(|error| error.to_string()); }
    #[cfg(target_os = "macos")]
    { crate::services::macos::show_panel_without_focus(&window).await }
    #[cfg(not(target_os = "macos"))]
    { window.show().map_err(|error| error.to_string()) }
}

/// Logical overlay dimensions (in CSS pixels)
// 480px text bubble, four 22.4px lines, 16px inner padding,
// and 12px transparent margins on each side (rounded up for DPI).
const OVERLAY_WIDTH: f64 = 504.0;
const OVERLAY_HEIGHT: f64 = 132.0;

/// Gap between the cursor/caret edge and the overlay window (in physical pixels)
const OVERLAY_GAP: i32 = 20;

/// Small horizontal inset so text doesn't start at the very edge of the pill (physical pixels)
const OVERLAY_LEFT_INSET: f64 = 12.0;

/// Raw anchor coordinates extracted from the caret or mouse position.
/// All values are in physical (screen) pixels.
struct OverlayAnchor {
    x: i32,
    y_below: i32,  // Y coordinate for placing the overlay below the anchor
    y_above: i32,  // Y coordinate of the anchor's top edge (before subtracting overlay height)
}

/// Retrieve the screen anchor point from the caret or mouse cursor.
#[cfg(target_os = "windows")]
fn get_overlay_anchor() -> OverlayAnchor {
    unsafe {
        use windows::Win32::Foundation::*;
        use windows::Win32::UI::WindowsAndMessaging::*;

        let fg_window = GetForegroundWindow();
        
        if fg_window.0 != std::ptr::null_mut() {
            let thread_id = GetWindowThreadProcessId(fg_window, None);
            let mut gui_info = GUITHREADINFO::default();
            gui_info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
            
            if GetGUIThreadInfo(thread_id, &mut gui_info).is_ok() {
                if gui_info.hwndCaret.0 != std::ptr::null_mut() {
                    // We need both top and bottom of the caret in screen coords
                    let mut pt_bottom = POINT { x: gui_info.rcCaret.left, y: gui_info.rcCaret.bottom };
                    let mut pt_top = POINT { x: gui_info.rcCaret.left, y: gui_info.rcCaret.top };
                    let _ = windows::Win32::Graphics::Gdi::ClientToScreen(gui_info.hwndCaret, &mut pt_bottom);
                    let _ = windows::Win32::Graphics::Gdi::ClientToScreen(gui_info.hwndCaret, &mut pt_top);
                    
                    return OverlayAnchor {
                        x: pt_bottom.x,
                        y_below: pt_bottom.y + OVERLAY_GAP,
                        y_above: pt_top.y - OVERLAY_GAP,
                    };
                }
            }
        }
        
        // Fallback: use mouse cursor position
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        OverlayAnchor {
            x: pt.x,
            y_below: pt.y + OVERLAY_GAP,
            y_above: pt.y - OVERLAY_GAP,
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn get_overlay_anchor() -> OverlayAnchor {
    // Non-Windows fallback: center of screen
    OverlayAnchor { x: 400, y_below: 500, y_above: 480 }
}

/// Smart placement algorithm that tries positions in priority order:
/// 1. Below-Right (preferred)  2. Below-Left  3. Above-Right  4. Above-Left
/// Falls back to clamped positioning if nothing fits perfectly.
fn get_overlay_target_position(app: &AppHandle, monitor: &tauri::Monitor, overlay_phys_width: f64, overlay_phys_height: f64) -> (i32, i32, bool) {
    #[cfg(target_os = "macos")]
    let _ = (overlay_phys_width, overlay_phys_height);
    #[cfg(not(target_os = "macos"))]
    let _ = app;
    let anchor = get_overlay_anchor();
    #[cfg(target_os = "macos")]
    let available_monitors = app.get_webview_window("main")
        .and_then(|window| window.available_monitors().ok()).unwrap_or_default();
    #[cfg(target_os = "macos")]
    let caret = crate::services::macos::focused_caret_bounds();
    #[cfg(target_os = "macos")]
    let caret_monitor = caret.as_ref().and_then(|rect| available_monitors.iter().find(|m| {
        let scale = m.scale_factor();
        let x = m.position().x as f64 / scale;
        let y = m.position().y as f64 / scale;
        rect.origin.x >= x && rect.origin.x < x + m.size().width as f64 / scale
            && rect.origin.y >= y && rect.origin.y < y + m.size().height as f64 / scale
    }));
    #[cfg(target_os = "macos")]
    let caret_found = caret.is_some() && caret_monitor.is_some();
    #[cfg(not(target_os = "macos"))]
    let caret_found = true;
    #[cfg(target_os = "macos")]
    let anchor = caret.zip(caret_monitor).map(|(rect, m)| {
        let scale = m.scale_factor();
        OverlayAnchor {
            x: (rect.origin.x * scale) as i32,
            y_below: ((rect.origin.y + rect.size.height) * scale) as i32 + OVERLAY_GAP,
            y_above: (rect.origin.y * scale) as i32 - OVERLAY_GAP,
        }
    }).or_else(|| {
        let window = app.get_webview_window("main")?;
        let position = window.inner_position().ok()?;
        let size = window.inner_size().ok()?;
        Some(OverlayAnchor {
            // The shared placement code subtracts this inset again.
            x: position.x + OVERLAY_LEFT_INSET as i32,
            y_below: position.y + size.height as i32 + OVERLAY_GAP,
            y_above: position.y - OVERLAY_GAP,
        })
    }).unwrap_or(anchor);
    #[cfg(target_os = "macos")]
    let monitor = available_monitors.iter().find(|m| {
        anchor.x >= m.position().x && anchor.x < m.position().x + m.size().width as i32
            && anchor.y_above >= m.position().y && anchor.y_above < m.position().y + m.size().height as i32
    }).unwrap_or(monitor);
    #[cfg(target_os = "macos")]
    let (overlay_phys_width, overlay_phys_height) = (
        OVERLAY_WIDTH * monitor.scale_factor(), OVERLAY_HEIGHT * monitor.scale_factor()
    );
    
    #[cfg(not(target_os = "macos"))]
    let (mon_x, mon_y, mon_right, mon_bottom) = (
        monitor.position().x as f64,
        monitor.position().y as f64,
        monitor.position().x as f64 + monitor.size().width as f64,
        monitor.position().y as f64 + monitor.size().height as f64,
    );
    #[cfg(target_os = "macos")]
    let (mon_x, mon_y, mon_right, mon_bottom) = {
        // The full display includes the Dock and menu bar. Reserve the whole
        // four-line host inside the usable area so upward growth stays visible.
        let area = monitor.work_area();
        let margin = 8.0 * monitor.scale_factor();
        (
            area.position.x as f64 + margin,
            area.position.y as f64 + margin,
            area.position.x as f64 + area.size.width as f64 - margin,
            area.position.y as f64 + area.size.height as f64 - margin,
        )
    };

    // Anchor X with a small left inset so text aligns naturally
    let anchor_x = anchor.x as f64 - OVERLAY_LEFT_INSET;
    let y_below = anchor.y_below as f64;
    let y_above = anchor.y_above as f64 - overlay_phys_height;

    // Helper: check if a rect fits within the monitor
    let fits = |x: f64, y: f64| -> bool {
        x >= mon_x && y >= mon_y
            && (x + overlay_phys_width) <= mon_right
            && (y + overlay_phys_height) <= mon_bottom
    };

    #[cfg(target_os = "macos")]
    {
        let x = anchor_x.clamp(mon_x, (mon_right - overlay_phys_width).max(mon_x));
        // The bubble grows upward from the host's bottom. Prefer anchoring
        // that edge above the caret, so the first line appears close to it.
        if caret_found && fits(x, y_above) {
            return (x as i32, y_above as i32, true);
        }
        // The fallback stays aligned with the main window even near a screen
        // edge, instead of jumping across the screen to its rightmost edge.
        if fits(x, y_below) {
            return (x as i32, y_below as i32, caret_found);
        }
        if fits(x, y_above) {
            return (x as i32, y_above as i32, caret_found);
        }
    }

    // Strategy 1: Below-Right (overlay starts at anchor, expands right and down)
    if fits(anchor_x, y_below) {
        return (anchor_x as i32, y_below as i32, caret_found);
    }

    // Strategy 2: Below-Left (shift left so overlay's right edge aligns with monitor right)
    let shifted_x = mon_right - overlay_phys_width;
    if fits(shifted_x, y_below) {
        return (shifted_x.max(mon_x) as i32, y_below as i32, caret_found);
    }

    // Strategy 3: Above-Right (flip above the caret, keep horizontal position)
    if fits(anchor_x, y_above) {
        return (anchor_x as i32, y_above as i32, caret_found);
    }

    // Strategy 4: Above-Left (flip above + shift left)
    if fits(shifted_x, y_above) {
        return (shifted_x.max(mon_x) as i32, y_above as i32, caret_found);
    }

    // Final fallback: clamp to monitor bounds
    let final_x = anchor_x.max(mon_x).min((mon_right - overlay_phys_width).max(mon_x));
    let final_y = y_below.max(mon_y).min((mon_bottom - overlay_phys_height).max(mon_y));
    (final_x as i32, final_y as i32, caret_found)
}

#[tauri::command]
pub async fn open_transcript_overlay(app: AppHandle) -> Result<(), String> {
    open_transcript_overlay_impl(app, true).await
}

#[cfg(target_os = "macos")]
pub async fn prepare_transcript_overlay(app: AppHandle) -> Result<(), String> {
    open_transcript_overlay_impl(app, false).await
}

async fn open_transcript_overlay_impl(app: AppHandle, show: bool) -> Result<(), String> {
    // Get monitor info for positioning
    let main_window = app.get_webview_window("main")
        .ok_or("Main window not found")?;
    let monitor = main_window.current_monitor().map_err(|e| e.to_string())?
        .ok_or("No monitor found")?;
    
    let scale = monitor.scale_factor();
    let phys_w = OVERLAY_WIDTH * scale;
    let phys_h = OVERLAY_HEIGHT * scale;

    // Calculate dynamic position
    let (target_x, target_y, caret_found) = get_overlay_target_position(&app, &monitor, phys_w, phys_h);
    #[cfg(target_os = "macos")]
    {
        let state = app.state::<OverlayCaretState>();
        let mut destination = state.0.lock().map_err(|_| "Overlay caret lock poisoned")?;
        *destination = if show && caret_found {
            crate::services::macos::frontmost_application_pid()
        } else {
            None
        };
    }
    #[cfg(not(target_os = "macos"))]
    let _ = caret_found;

    // If overlay window already exists, update pos and show
    if let Some(window) = app.get_webview_window("transcript_overlay") {
        window.set_position(tauri::Position::Physical(tauri::PhysicalPosition { x: target_x, y: target_y })).ok();
        if show { wait_for_frontend(&app, "transcript_overlay").await?; }
        if show && !window.is_visible().map_err(|e| e.to_string())? {
            #[cfg(target_os = "macos")]
            crate::services::macos::show_panel_without_focus(&window).await?;
            #[cfg(not(target_os = "macos"))]
            window.show().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }

    // Create the overlay window
    let overlay = tauri::WebviewWindowBuilder::new(
        &app,
        "transcript_overlay",
        tauri::WebviewUrl::App("../overlay/index.html".into())
    )
    .title("Transcript Overlay")
    .inner_size(OVERLAY_WIDTH, OVERLAY_HEIGHT)
    .resizable(false)
    .decorations(false)
    .shadow(false)
    .transparent(true)
    .visible(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .focusable(false)
    .focused(false)
    .build()
    .map_err(|e| e.to_string())?;

    // Convert the macOS overlay on AppKit's thread before its first show.
    #[cfg(target_os = "macos")]
    {
        let window = overlay.clone();
        let dark = get_settings_sync(&app)?.dark_mode_enabled;
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.run_on_main_thread(move || {
            let result = crate::services::macos::configure_dictation_window(&window)
                .map_err(|error| error.to_string())
                .and_then(|_| crate::services::macos::apply_window_material(&window, dark, 12.0));
            // Preparation happens at startup, before there is any transcript.
            // Do not expose the full transparent host as a frosted rectangle.
            if result.is_ok() {
                unsafe {
                    if let Ok(pointer) = window.ns_view() {
                        let view = &*(pointer as *const tauri_nspanel::objc2_app_kit::NSView);
                        if let Some(effect) = crate::services::macos::window_material_view(view) {
                            effect.setHidden(true);
                        }
                    }
                }
            }
            let _ = tx.send(result);
        }).map_err(|error| error.to_string())?;
        rx.await.map_err(|error| error.to_string())??;
        overlay.set_ignore_cursor_events(true).map_err(|error| error.to_string())?;
    }

    // Position the window
    overlay.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
        x: target_x,
        y: target_y,
    })).map_err(|e| e.to_string())?;

    if show {
        wait_for_frontend(&app, "transcript_overlay").await?;
        #[cfg(target_os = "macos")]
        crate::services::macos::show_panel_without_focus(&overlay).await?;
        #[cfg(not(target_os = "macos"))]
        overlay.show().map_err(|error| error.to_string())?;
    }

    // Apply click-through and no-activate styles on Windows
    #[cfg(target_os = "windows")]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = overlay.window_handle() {
            if let RawWindowHandle::Win32(win32_handle) = handle.as_raw() {
                let hwnd = win32_handle.hwnd.get() as isize;
                unsafe {
                    use windows::Win32::UI::WindowsAndMessaging::*;
                    let hwnd_win = windows::Win32::Foundation::HWND(hwnd as *mut _);
                    let ex_style = GetWindowLongW(hwnd_win, GWL_EXSTYLE);
                    SetWindowLongW(
                        hwnd_win,
                        GWL_EXSTYLE,
                        ex_style | WS_EX_TRANSPARENT.0 as i32 | WS_EX_NOACTIVATE.0 as i32 | WS_EX_LAYERED.0 as i32 | WS_EX_TOOLWINDOW.0 as i32
                    );
                }
            }
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn close_transcript_overlay(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("transcript_overlay") {
        // Clear text before hiding
        let _ = window.eval("if(window.__clearOverlayText__) window.__clearOverlayText__()");
        window.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn update_transcript_overlay(app: AppHandle, text: String) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("transcript_overlay") {
        // Escape text for JS string
        let escaped = text.replace('\\', "\\\\").replace('\'', "\\'").replace('\n', " ");
        let _ = window.eval(&format!("if(window.__updateOverlayText__) window.__updateOverlayText__('{}')" , escaped));
    }
    Ok(())
}

#[tauri::command]
pub async fn reposition_transcript_overlay(app: AppHandle) -> Result<bool, String> {
    if let Some(window) = app.get_webview_window("transcript_overlay") {
        if let Ok(Some(monitor)) = window.current_monitor() {
            let scale = monitor.scale_factor();
            let phys_w = OVERLAY_WIDTH * scale;
            let phys_h = OVERLAY_HEIGHT * scale;
            let (target_x, target_y, caret_found) = get_overlay_target_position(&app, &monitor, phys_w, phys_h);
            #[cfg(target_os = "macos")]
            {
                let pid = crate::services::macos::frontmost_application_pid();
                let state = app.state::<OverlayCaretState>();
                let mut destination = state.0.lock().map_err(|_| "Overlay caret lock poisoned")?;
                if !caret_found && pid.is_some() && *destination == pid {
                    // Committing text can briefly invalidate the editor's AX range.
                    // Keep the established position while the frontend retries.
                    return Ok(false);
                }
                *destination = if caret_found { pid } else { None };
            }
            window.set_position(tauri::Position::Physical(tauri::PhysicalPosition { x: target_x, y: target_y })).map_err(|error| error.to_string())?;
            return Ok(caret_found);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod rewrite_model_tests {
    use super::*;

    #[test]
    fn retired_sambanova_transcription_migrates() {
        let mut value = serde_json::to_value(Settings::default()).unwrap();
        value["api_service"] = serde_json::json!("sambanova");
        let settings: Settings = serde_json::from_value(value).unwrap();
        assert_eq!(settings.api_service, "groq");
        crate::commands::backup::validate(&settings).unwrap();
    }

    #[test]
    fn rewrite_defaults_retired_models_and_cerebras_backups() {
        assert_eq!(Settings::default().rewrite_provider, "gemini-flash-lite");
        for model in ["sambanova", "inception", "inception-mercury-3", "cerebras", "nvidia"] {
            let mut value = serde_json::to_value(Settings::default()).unwrap();
            value["rewrite_provider"] = serde_json::json!(model);
            let settings: Settings = serde_json::from_value(value).unwrap();
            let expected = if ["cerebras", "nvidia"].contains(&model) { model } else { "gemini-flash-lite" };
            assert_eq!(settings.rewrite_provider, expected);
            crate::commands::backup::validate(&settings).unwrap();
            assert_eq!(serde_json::to_value(settings).unwrap()["rewrite_provider"], expected);
        }
        assert_eq!(crate::services::credentials::provider("cerebras").unwrap(), "cerebras");
        assert_eq!(crate::services::credentials::provider("nvidia").unwrap(), "nvidia");
    }

    #[test]
    fn retired_rewrite_selections_migrate_and_roundtrip_as_helium() {
        for model in ["gemini-hydrogen", "gemini-flash", "gemini-helium"] {
            let mut value = serde_json::to_value(Settings::default()).unwrap();
            value["rewrite_provider"] = serde_json::json!(model);
            let settings: Settings = serde_json::from_value(value).unwrap();
            assert_eq!(settings.rewrite_provider, "gemini-helium");
            crate::commands::backup::validate(&settings).unwrap();
            assert_eq!(serde_json::to_value(&settings).unwrap()["rewrite_provider"], "gemini-helium");
        }
    }
}
