use tauri::{Emitter, Manager, AppHandle};
use tauri::tray::{TrayIconBuilder, MouseButton, MouseButtonState, TrayIconEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
#[cfg(not(target_os = "macos"))]
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use serde_json::json;
use tokio::sync::mpsc;
use tokio::time::{sleep, Duration};

mod commands;
mod providers;
mod services;
mod vad;
mod voice_commands;

use commands::streaming::StreamingState;
use commands::settings::Settings;

#[tauri::command]
fn set_fn_recording_state(active: bool) {
    #[cfg(target_os = "macos")]
    services::fn_shortcut::recording(active);
    #[cfg(not(target_os = "macos"))]
    let _ = active;
}

pub fn register_shortcuts(app: &AppHandle) -> Result<(), String> {
    let mut failures = Vec::new();
    // Load settings to get custom shortcuts
    let settings = match commands::settings::get_settings_sync(app) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("[HOTKEY] Failed to load settings, using defaults: {}", e);
            Settings::default()
        }
    };

    let gs = app.global_shortcut();
    let shortcuts = &settings.keyboard_shortcuts;
    let push_to_talk = settings.push_to_talk_enabled;

    #[cfg(target_os = "macos")]
    services::fn_shortcut::configure(app, shortcuts.toggle_recording == "Fn", push_to_talk);

    // Toggle recording (supports both push-to-talk and toggle modes)
    if let Ok(shortcut) = shortcuts.toggle_recording.parse::<Shortcut>() {
        if let Err(e) = gs.on_shortcut(shortcut, move |app, _shortcut, event| {
            if let Some(window) = app.get_webview_window("main") {
                if push_to_talk {
                    // Push-to-talk mode: hold to record, release to stop
                    match event.state {
                        ShortcutState::Pressed => {
                            let _ = window.emit("start-recording", ());
                        }
                        ShortcutState::Released => {
                            let _ = window.emit("stop-recording", ());
                        }
                    }
                } else {
                    // Toggle mode: press once to start/stop
                    if event.state == ShortcutState::Pressed {
                        let _ = window.emit("toggle-recording", ());
                    }
                }
            }
        }) {
            eprintln!("[HOTKEY] Failed to register {}: {}", shortcuts.toggle_recording, e);
            failures.push(shortcuts.toggle_recording.clone());
        }
    }

    // Toggle debug
    if let Ok(shortcut) = shortcuts.toggle_debug.parse::<Shortcut>() {
        if let Err(e) = gs.on_shortcut(shortcut, |app, _event, _shortcut| {
            if let Some(window) = app.get_webview_window("main") {
                if window.is_devtools_open() {
                    let _ = window.close_devtools();
                } else {
                    let _ = window.open_devtools();
                }
            }
        }) {
            eprintln!("[HOTKEY] Failed to register {}: {}", shortcuts.toggle_debug, e);
            failures.push(shortcuts.toggle_debug.clone());
        }
    }

    // Toggle view
    if let Ok(shortcut) = shortcuts.toggle_view.parse::<Shortcut>() {
        if let Err(e) = gs.on_shortcut(shortcut, |app, _event, _shortcut| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.emit("toggle-view", ());
            }
        }) {
            eprintln!("[HOTKEY] Failed to register {}: {}", shortcuts.toggle_view, e);
            failures.push(shortcuts.toggle_view.clone());
        }
    }

    // Text rewrite shortcut - frontend handles smart selection
    if let Ok(shortcut) = shortcuts.rewrite.parse::<Shortcut>() {
        if let Err(e) = gs.on_shortcut(shortcut, |app, _shortcut, event| {
            if event.state == ShortcutState::Released {
                if let Some(window) = app.get_webview_window("main") {
                    let window_clone = window.clone();
                    tauri::async_runtime::spawn(async move {
                        // Wait a bit for all modifiers from the hotkey to be released
                        sleep(Duration::from_millis(200)).await;
                        // Emit trigger - frontend performRewrite() handles selection logic
                        let _ = window_clone.emit("sparkle-trigger", ());
                    });
                }
            }
        }) {
            eprintln!("[HOTKEY] Failed to register {}: {}", shortcuts.rewrite, e);
            failures.push(shortcuts.rewrite.clone());
        }
    }

    // Toggle settings
    if let Ok(shortcut) = shortcuts.toggle_settings.parse::<Shortcut>() {
        if let Err(e) = gs.on_shortcut(shortcut, |app, _event, _shortcut| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.emit("toggle-settings", ());
            }
        }) {
            eprintln!("[HOTKEY] Failed to register {}: {}", shortcuts.toggle_settings, e);
            failures.push(shortcuts.toggle_settings.clone());
        }
    }

    // Close app
    if let Ok(shortcut) = shortcuts.close_app.parse::<Shortcut>() {
        if let Err(e) = gs.on_shortcut(shortcut, |app, _event, _shortcut| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.close();
            }
            if let Some(settings) = app.get_webview_window("settings") {
                let _ = settings.close();
            }
        }) {
            eprintln!("[HOTKEY] Failed to register {}: {}", shortcuts.close_app, e);
            failures.push(shortcuts.close_app.clone());
        }
    }
    if failures.is_empty() { Ok(()) } else {
        Err(format!("Could not register these shortcuts: {}. They may be used by another app.", failures.join(", ")))
    }
}

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
#[cfg(not(target_os = "macos"))]
use enigo::{Enigo, Settings as EnigoSettings};

pub struct QuitState(pub AtomicBool);
pub struct EnigoState(pub Mutex<services::platform::NativeInput>);

fn tray_labels(lang: &str, main_visible: bool) -> (&'static str, &'static str, &'static str) {
    let (quit, settings, show, hide) = match lang {
        "it" => ("Esci", "Impostazioni", "Mostra", "Nascondi"),
        "es" => ("Salir", "Configuración", "Mostrar", "Ocultar"),
        "fr" => ("Quitter", "Paramètres", "Afficher", "Masquer"),
        "de" => ("Beenden", "Einstellungen", "Anzeigen", "Verbergen"),
        "nl" => ("Afsluiten", "Instellingen", "Weergeven", "Verbergen"),
        "pt" => ("Sair", "Configurações", "Mostrar", "Ocultar"),
        "zh" => ("退出", "设置", "显示", "隐藏"),
        "ja" => ("終了", "設定", "表示", "非表示"),
        "ru" => ("Выход", "Настройки", "Показать", "Скрыть"),
        _ => ("Quit", "Settings", "Show", "Hide"),
    };
    (quit, settings, if main_visible { hide } else { show })
}

fn tray_view_label(lang: &str, compact: bool) -> &'static str {
    let (compact_view, expanded_view) = match lang {
        "it" => ("Compatta", "Estesa"),
        "es" => ("Compacta", "Ampliada"),
        "fr" => ("Compacte", "Étendue"),
        "de" => ("Kompakt", "Erweitert"),
        "nl" => ("Compact", "Uitgebreid"),
        "pt" => ("Compacta", "Expandida"),
        "zh" => ("紧凑", "展开"),
        "ja" => ("コンパクト", "拡大"),
        "ru" => ("Компактный", "Развёрнутый"),
        _ => ("Compact", "Expanded"),
    };
    if compact { expanded_view } else { compact_view }
}

// Shared by the tray icon and the main window's context menu.
fn show_app_menu(app: &AppHandle, position: tauri::PhysicalPosition<f64>) -> bool {
    let settings = commands::settings::get_settings_sync(app).unwrap_or_default();
    let theme = if settings.dark_mode_enabled { "dark" } else { "light" };
    // Refresh the action label from the actual window visibility on every open.
    // The compact handle still counts as a visible main window.
    let main_visible = app.get_webview_window("main")
        .and_then(|window| window.is_visible().ok())
        .unwrap_or(false);
    let (quit_label, settings_label, show_label) = tray_labels(settings.app_language.as_str(), main_visible);
    let labels = json!({
        "quit": quit_label,
        "settings": settings_label,
        "show": show_label,
        "view": tray_view_label(settings.app_language.as_str(), settings.compact_mode)
    });

    // Get pre-created tray menu window
    let Some(tray_menu_wnd) = app.get_webview_window("tray_menu") else {
        return false;
    };

    let _ = tray_menu_wnd.eval(&format!(
        "document.documentElement.classList.add('window-initializing'); document.documentElement.setAttribute('data-theme', '{}');",
        theme
    ));

    let _ = tray_menu_wnd.eval(&format!(
        "window.__TRAY_LABELS__ = {}; if (window.__applyTrayLabels__) window.__applyTrayLabels__();",
        labels.to_string()
    ));

    if tray_menu_wnd.is_visible().unwrap_or(false) {
        let _ = tray_menu_wnd.hide();
        return false;
    }

    let scale = tray_menu_wnd.scale_factor().unwrap_or(1.0);
    let gap_px = 12.0 * scale;

    let (menu_w_px, menu_h_px) = if let Ok(size_guard) =
        app.state::<commands::settings::TrayMenuSizeState>().0.lock()
    {
        if let Some((w, h)) = *size_guard {
            let _ = tray_menu_wnd
                .set_size(tauri::Size::Logical(tauri::LogicalSize { width: w, height: h }));
            (w * scale, h * scale)
        } else {
            let current_size = tray_menu_wnd.inner_size().ok();
            (
                current_size.as_ref().map(|s| s.width as f64).unwrap_or(200.0 * scale),
                current_size.as_ref().map(|s| s.height as f64).unwrap_or(170.0 * scale),
            )
        }
    } else {
        let current_size = tray_menu_wnd.inner_size().ok();
        (
            current_size.as_ref().map(|s| s.width as f64).unwrap_or(200.0 * scale),
            current_size.as_ref().map(|s| s.height as f64).unwrap_or(170.0 * scale),
        )
    };

    let anchor_x = position.x;
    let anchor_y = position.y;

    let (work_left, work_top, work_right, work_bottom) = {
        #[cfg(target_os = "windows")]
        {
            services::windows_focus::get_work_area_for_point(
                anchor_x as i32,
                anchor_y as i32,
            )
            .unwrap_or((0, 0, i32::MAX, i32::MAX))
        }
        #[cfg(target_os = "macos")]
        {
            // Use the monitor containing the click, including displays whose
            // origin is negative. Windows retains its native work-area path.
            let monitor = tray_menu_wnd.monitor_from_point(anchor_x, anchor_y)
                .ok().flatten().or_else(|| tray_menu_wnd.primary_monitor().ok().flatten());
            match monitor {
                Some(monitor) => {
                    let work_area = monitor.work_area();
                    let position = &work_area.position;
                    let size = &work_area.size;
                    (position.x, position.y, position.x.saturating_add(size.width as i32),
                        position.y.saturating_add(size.height as i32))
                }
                None => (0, 0, i32::MAX, i32::MAX),
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            (0, 0, i32::MAX, i32::MAX)
        }
    };

    if let Ok(mut anchor_guard) =
        app.state::<commands::settings::TrayMenuAnchorState>().0.lock()
    {
        *anchor_guard = Some(commands::settings::TrayMenuAnchor {
            anchor_x,
            anchor_y_top: anchor_y,
            anchor_y_bottom: anchor_y,
            work_left,
            work_top,
            work_right,
            work_bottom,
        });
    }

    let min_x = (work_left as f64) + gap_px;
    let min_y = (work_top as f64) + gap_px;
    let max_x = (work_right as f64) - menu_w_px - gap_px;
    let max_y = (work_bottom as f64) - menu_h_px - gap_px;

    let clamp = |value: f64, min: f64, max: f64| -> f64 {
        if max < min {
            return min;
        }
        value.max(min).min(max)
    };

    let mut x = clamp(anchor_x - (menu_w_px / 2.0), min_x, max_x);
    let y_below = anchor_y + gap_px;
    let y_above = anchor_y - menu_h_px - gap_px;
    let mut y = if y_below + menu_h_px <= work_bottom as f64 {
        y_below
    } else if y_above >= min_y {
        y_above
    } else {
        clamp(anchor_y - (menu_h_px / 2.0), min_y, max_y)
    };

    x = clamp(x, min_x, max_x);
    y = clamp(y, min_y, max_y);

    let _ = tray_menu_wnd.set_position(tauri::Position::Physical(
        tauri::PhysicalPosition { x: x as i32, y: y as i32 },
    ));
    let from_bottom = anchor_y > y + menu_h_px / 2.0;
    let _ = tray_menu_wnd.eval(&format!(
        "window.__TRAY_OPEN_FROM_BOTTOM__ = {}; window.__TRAY_PRESENT_REQUESTED__ = true; window.__presentTrayMenu?.();",
        from_bottom
    ));

    true
}

pub(crate) fn monitor_app_menu(wnd: tauri::WebviewWindow) {
    {
        tauri::async_runtime::spawn(async move {
            #[cfg(target_os = "windows")]
            use windows::Win32::Foundation::POINT;
            #[cfg(target_os = "windows")]
            use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
            #[cfg(target_os = "windows")]
            use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

            loop {
                sleep(Duration::from_millis(25)).await;

                if !wnd.is_visible().unwrap_or(false) {
                    // Covers every dismissal path: Escape, action selection,
                    // focus loss, outside clicks, or another window hiding it.
                    if let Some(main) = wnd.app_handle().get_webview_window("main") {
                        let _ = main.emit("app-menu-closed", ());
                    }
                    break;
                }

                #[cfg(target_os = "windows")]
                unsafe {
                    let mut pt = POINT { x: 0, y: 0 };
                    if GetCursorPos(&mut pt).is_err() {
                        continue;
                    }

                    let l = GetAsyncKeyState(0x01);
                    let r = GetAsyncKeyState(0x02);
                    let is_down = ((l as u16) & 0x8000) != 0
                        || ((r as u16) & 0x8000) != 0;
                    if !is_down {
                        continue;
                    }

                    if let (Ok(pos), Ok(size)) = (wnd.outer_position(), wnd.outer_size()) {
                        let left = pos.x;
                        let top = pos.y;
                        let right = left + size.width as i32;
                        let bottom = top + size.height as i32;

                        let inside = pt.x >= left
                            && pt.x <= right
                            && pt.y >= top
                            && pt.y <= bottom;
                        if !inside {
                            let _ = wnd.hide();
                            continue;
                        }
                    } else {
                        let _ = wnd.hide();
                        continue;
                    }
                }
            }
        });
    }
}

#[tauri::command]
fn show_main_context_menu(app: AppHandle, window: tauri::WebviewWindow) -> Result<bool, String> {
    if window.label() != "main" {
        return Err("This context menu is only available from the main window".to_string());
    }
    // Native screen coordinates account for display scaling and negative monitor positions.
    let position = window.cursor_position().map_err(|error| error.to_string())?;
    Ok(show_app_menu(&app, position))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());
    #[cfg(not(target_os = "macos"))]
    let builder = builder.plugin(tauri_plugin_autostart::init(
        MacosLauncher::LaunchAgent, Some(vec![]),
    ));
    builder
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::settings::FrontendReadyState::default())
        .manage(commands::settings::OverlayCaretState::default())
        .manage(StreamingState::default())
        .manage(commands::backup::ConfigurationActivity::default())
        .manage(commands::settings::ReleaseState::default())
        .manage(QuitState(AtomicBool::new(false)))
        .manage(commands::settings::TrayMenuAnchorState(Mutex::new(None)))
        .manage(commands::settings::TrayMenuSizeState(Mutex::new(None)))
        .setup(|app| {
            commands::onboarding::initialize(app.handle())?;
            #[cfg(target_os = "macos")]
            app.manage(services::composition::CompositionState::default());
            // AppKit-backed input initialization belongs on the main thread.
            #[cfg(not(target_os = "macos"))]
            app.manage(EnigoState(Mutex::new(Enigo::new(&EnigoSettings::default())?)));
            #[cfg(target_os = "macos")]
            app.manage(EnigoState(Mutex::new(services::macos::MacInput::new(app.handle().clone()))));
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                if let Some(window) = app.get_webview_window("main") {
                    services::macos::configure_dictation_window(&window)?;
                    let dark = commands::settings::get_settings_sync(app.handle())?.dark_mode_enabled;
                    services::macos::apply_window_material(&window, dark, 14.0)?;
                }
            }
            if let Err(error) = commands::settings::prepare_error_overlay(app.handle()) {
                eprintln!("Failed to prepare message overlay: {}", error);
            }
            // Initialize VAD session manager
            let vad_manager = vad::VadSessionManager::new(app.handle().clone());
            app.manage(vad_manager);
            
            // Register global shortcuts from settings
            // Wry activates NSApplication when creating a macOS WebView, even
            // when hidden. Create the overlay at launch rather than while the
            // user is editing in another app; later shows only order the panel.
            #[cfg(target_os = "macos")]
            {
                let app_handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(error) = commands::settings::prepare_transcript_overlay(app_handle).await {
                        eprintln!("Failed to prepare transcript overlay: {}", error);
                    }
                });
            }
            if let Err(error) = register_shortcuts(app.handle()) {
                eprintln!("[HOTKEY] {}", error);
            }

            // Pre-create tray menu window (hidden) so it's ready for first right-click
            let tray_menu_builder = tauri::WebviewWindowBuilder::new(
                app,
                "tray_menu",
                tauri::WebviewUrl::App("../tray-menu/index.html".into()),
            )
            .title("Tray Menu")
            .inner_size(200.0, 170.0)
            .resizable(false)
            .decorations(false)
            .shadow(false)
            .transparent(true)
            .visible(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .focusable(true);

            if let Ok(tray_menu_wnd) = tray_menu_builder.build() {
                #[cfg(target_os = "macos")]
                {
                    let dark = commands::settings::get_settings_sync(app.handle())?.dark_mode_enabled;
                    services::macos::apply_window_material(&tray_menu_wnd, dark, 12.0)?;
                }
                let ever_focused = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                let w_ref = tray_menu_wnd.clone();
                let ever_focused_ref = ever_focused.clone();
                tray_menu_wnd.on_window_event(move |event| {
                    match event {
                        tauri::WindowEvent::Focused(true) => {
                            ever_focused_ref.store(true, Ordering::Relaxed);
                        }
                        tauri::WindowEvent::Focused(false) => {
                            if ever_focused_ref.load(Ordering::Relaxed) {
                                let _ = w_ref.hide();
                            }
                        }
                        tauri::WindowEvent::CloseRequested { api, .. } => {
                            api.prevent_close();
                            let _ = w_ref.hide();
                        }
                        _ => {}
                    }
                });
            }

            TrayIconBuilder::new()
                .icon(tauri::image::Image::from_bytes(include_bytes!("../../assets/icons/icon.ico"))?)
                .tooltip("Dictate")
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    match event {
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } => {
                            let app = tray.app_handle();
                            if let Some(window) = app.get_webview_window("main") {
                                if window.is_visible().unwrap_or(false) {
                                    let _ = window.hide();
                                } else {
                                    let _ = window.show();
                                    let _ = window.set_focus();
                                }
                            }
                        }
                        TrayIconEvent::Click {
                            button: MouseButton::Right,
                            button_state: MouseButtonState::Up,
                            position,
                            rect: _,
                            ..
                        } => {
                            show_app_menu(tray.app_handle(), position);
                        }
                        _ => {}
                    }
                })
                .build(app)?;

            // Apply Windows-specific no-activate style to prevent focus stealing
            #[cfg(target_os = "windows")]
            if let Some(window) = app.get_webview_window("main") {
                use raw_window_handle::{HasWindowHandle, RawWindowHandle};
                
                if let Ok(handle) = window.window_handle() {
                    if let RawWindowHandle::Win32(win32_handle) = handle.as_raw() {
                        let hwnd = win32_handle.hwnd.get() as isize;
                        println!("[SETUP] Applying WS_EX_NOACTIVATE to main window");
                        let _ = services::windows_focus::set_window_no_activate(hwnd);
                    }
                }
            }

            // Migrate once on macOS; thereafter the OS is the source of truth.
            #[cfg(target_os = "macos")]
            {
                let enabled = commands::settings::get_settings_sync(app.handle())?.autostart_enabled;
                if let Err(error) = services::login_item::migrate(app.handle(), enabled) {
                    eprintln!("Login-item migration failed: {}", error);
                }
            }
            // Preserve the existing startup integration on other platforms.
            #[cfg(not(target_os = "macos"))]
            {
                let settings = commands::settings::get_settings_sync(&app.handle())
                    .unwrap_or_default();
                let autostart_manager = app.autolaunch();
                if settings.autostart_enabled {
                    let _ = autostart_manager.enable();
                } else {
                    let _ = autostart_manager.disable();
                }
            }

            // Restore window size and position based on preferences
            if let Some(window) = app.get_webview_window("main") {
                let app_handle = app.app_handle().clone();
                let window_clone = window.clone();
                
                tauri::async_runtime::spawn(async move {
                    let mut start_hidden = false;
                    if let Ok(settings) = commands::settings::get_settings_sync(&app_handle) {
                        start_hidden = settings.start_hidden;
                        // Restore compact mode
                        if settings.compact_mode {
                            let _ = window_clone.set_size(tauri::Size::Logical(tauri::LogicalSize {
                                width: commands::settings::COMPACT_MAIN_WINDOW_WIDTH,
                                height: commands::settings::COMPACT_MAIN_WINDOW_HEIGHT,
                            }));
                        }
                        
                        // Restore window position
                        if let Some(pos) = settings.main_window_position {
                            let _ = window_clone.set_position(tauri::Position::Physical(tauri::PhysicalPosition {
                                x: pos.x,
                                y: pos.y,
                            }));
                        } else {
                            // No stored position
                        }
                    }
                    
                    // Show window after positioning (prevents flash) if not starting hidden
                    if !start_hidden {
                        if let Err(error) = commands::settings::wait_for_frontend(window_clone.app_handle(), "main").await {
                            eprintln!("Main window initialization failed: {}", error);
                            return;
                        }
                        let _ = window_clone.show();
                    }
                });
                
                // Debounced position saving (like Electron: 75ms after last move)
                let app_handle_move = app.app_handle().clone();
                let (tx, mut rx) = mpsc::channel::<(i32, i32)>(100);
                
                // Spawn a task to handle debounced saves
                tauri::async_runtime::spawn(async move {
                    while let Some((x, y)) = rx.recv().await {
                        // Wait for 75ms - if another position comes in, this will be cancelled
                        sleep(Duration::from_millis(75)).await;
                        
                        // Drain any pending positions (only save the latest)
                        let mut latest_x = x;
                        let mut latest_y = y;
                        while let Ok((new_x, new_y)) = rx.try_recv() {
                            latest_x = new_x;
                            latest_y = new_y;
                        }
                        
                        let _ = commands::settings::save_window_position(app_handle_move.clone(), latest_x, latest_y).await;
                    }
                });
                
                // Listen for events
                let window_ref = window.clone();
                window.on_window_event(move |event| {
                    match event {
                        tauri::WindowEvent::Moved(position) => {
                            // Send position to debouncer
                            let _ = tx.try_send((position.x, position.y));
                        }
                        tauri::WindowEvent::CloseRequested { api, .. } => {
                            let app_handle = window_ref.app_handle();
                            
                            // Check global quit state
                            let quit_state = app_handle.state::<QuitState>();
                            if quit_state.0.load(Ordering::Relaxed) {
                                return;
                            }
                            
                            let settings_result = commands::settings::get_settings_sync(app_handle);
                            
                            match settings_result {
                                Ok(settings) => {
                                    if settings.close_to_tray {
                                        api.prevent_close();
                                        let _ = window_ref.hide();
                                    } else {
                                        // Close to tray is OFF - exit the app completely
                                        app_handle.exit(0);
                                    }
                                }
                                Err(_) => {
                                    // Default to safe behavior (hide) if settings fail
                                    api.prevent_close();
                                    let _ = window_ref.hide();
                                }
                            }
                        }
                        _ => {}
                    }
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::transcribe_audio_segment,
            commands::insert_text,
            commands::begin_live_composition,
            commands::end_live_composition,
            commands::setup_live_composition,
            commands::ensure_input_permission,
            commands::compact_pointer_position,
            commands::select_all_text,
            commands::copy_selected_text,
            commands::clear_clipboard,
            commands::copy_selected_or_all_text,
            commands::rewrite_text,
            commands::get_settings,
            commands::save_api_key,
            commands::delete_api_key,
            commands::credential_status,
            commands::get_saved_api_keys,
            commands::set_configuration_activity,
            commands::get_setup_recording_state,
            commands::export_settings,
            commands::import_settings,
            commands::reset_settings,
            commands::save_settings,
            commands::reregister_shortcuts,
            set_fn_recording_state,
            commands::apply_theme,
            commands::open_settings_window,
            commands::exit_app,
            commands::tray_menu_ready,
            commands::frontend_ready,
            commands::present_tray_menu,
            show_main_context_menu,
            commands::toggle_main_window,
            commands::toggle_compact_mode,
            commands::emit_toggle_view,
            commands::save_window_position,
            commands::get_app_version,
            commands::get_latest_release_tag,
            commands::update_settings_size,
            commands::present_settings_window,
            commands::update_main_material_bounds,
            commands::onboarding_status,
            commands::save_onboarding_progress,
            commands::onboarding_accessibility,
            commands::onboarding_microphone_settings,
            commands::onboarding_record,
            commands::update_main_cursor,
            commands::update_tray_menu_size,
            commands::start_streaming_transcription,
            commands::send_streaming_audio,
            commands::stop_streaming_transcription,
            commands::vad::vad_create_session,
            commands::vad::vad_push_frame,
            commands::vad::vad_stop_session,
            commands::vad::vad_destroy_session,
            commands::set_autostart_enabled,
            commands::get_autostart_enabled,
            commands::open_transcript_overlay,
            commands::show_error_overlay,
            commands::play_audio_cue,
            commands::prepare_error_message,
            commands::set_error_overlay_visible,
            commands::close_transcript_overlay,
            commands::update_transcript_overlay,
            commands::reposition_transcript_overlay,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
