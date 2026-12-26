use tauri::AppHandle;

pub async fn composition_owner(app: &AppHandle, mode: &str) -> Result<Option<String>, String> {
    if mode != "live_composition" { return Ok(None); }
    #[cfg(target_os = "macos")]
    { super::composition::owner(app).await.map(Some) }
    #[cfg(not(target_os = "macos"))]
    { let _ = app; Err("Live composition is available on macOS. Choose Typing or Clipboard.".into()) }
}

pub async fn insert(app: &AppHandle, text: &str, mode: &str, owner: Option<&str>) -> Result<(), String> {
    let result = match mode {
        "typing" => super::direct_typing::inject_text_native(text, app),
        "live_composition" => {
            let owner = owner.ok_or("No active live-composition session")?;
            composition_update(app, Some(owner), "commit", text).await
        },
        _ => super::clipboard_paste::insert_text_via_clipboard(text, app),
    };
    if result.is_ok() && !text.trim().is_empty() {
        use tauri::{Emitter, Manager};
        if let Some(window) = app.get_webview_window("settings") {
            let _ = window.emit("setup-text-inserted", text.chars().count());
        }
    }
    result
}

pub async fn composition_update(app: &AppHandle, owner: Option<&str>, operation: &str, text: &str) -> Result<(), String> {
    let Some(owner) = owner else { return Ok(()); };
    #[cfg(target_os = "macos")]
    let result = super::composition::update(app, owner, operation, text).await;
    #[cfg(not(target_os = "macos"))]
    let result: Result<(), String> = { let _ = (app, owner, operation, text); Err("Live composition is available on macOS.".into()) };
    result
}
