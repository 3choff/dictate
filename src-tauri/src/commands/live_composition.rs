use tauri::AppHandle;

#[tauri::command]
pub async fn begin_live_composition(app: AppHandle) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        crate::services::composition::begin(&app).await
    }
    #[cfg(not(target_os = "macos"))]
    { let _ = app; Err("Live composition is available on macOS.".into()) }
}

#[tauri::command]
pub async fn end_live_composition(app: AppHandle, owner: String) -> Result<(), String> {
    crate::services::text_insertion::composition_update(&app, Some(&owner), "end", "").await
}

#[tauri::command]
pub async fn setup_live_composition(app: AppHandle, action: String) -> Result<bool, String> {
    #[cfg(target_os = "macos")]
    {
        match action.as_str() {
            "installed" => crate::services::composition::installed(&app).await,
            "activate" => {
                if !crate::services::composition::installed(&app).await? {
                    crate::services::composition::install(&app).await?;
                }
                crate::services::composition::enable(&app).await
                    .map_err(|error| format!("Dictate Live is installed. {error}"))?;
                Ok(true)
            }
            _ => Err("Unknown input-method setup action".into()),
        }
    }
    #[cfg(not(target_os = "macos"))]
    { let _ = (app, action); Err("Live composition is available on macOS.".into()) }
}
