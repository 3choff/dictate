use crate::services::{clipboard_paste, direct_typing};
use tauri::AppHandle;

#[tauri::command]
pub async fn insert_text(
    text: String,
    insertion_mode: String,
    app_handle: AppHandle,
) -> Result<(), String> {
    let owner = crate::services::text_insertion::composition_owner(&app_handle, &insertion_mode).await?;
    crate::services::text_insertion::insert(&app_handle, &text, &insertion_mode, owner.as_deref()).await
}

#[tauri::command]
pub async fn select_all_text(app_handle: AppHandle) -> Result<(), String> {
    direct_typing::send_key_combo_native("primary", "a", &app_handle)
        .map_err(|e| format!("Failed to select all: {}", e))
}

#[tauri::command]
pub fn ensure_input_permission() -> Result<(), String> {
    crate::services::platform::ensure_accessibility()
}

#[tauri::command]
pub async fn copy_selected_text(app_handle: AppHandle) -> Result<String, String> {
    clipboard_paste::copy_selected_text(&app_handle)
}

#[tauri::command]
pub async fn clear_clipboard(app_handle: AppHandle) -> Result<(), String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    app_handle.clipboard()
        .write_text("")
        .map_err(|e| format!("Failed to clear clipboard: {}", e))
}

#[tauri::command]
pub async fn copy_selected_or_all_text(app_handle: AppHandle) -> Result<String, String> {
    clipboard_paste::copy_selected_or_all_text(&app_handle)
}
