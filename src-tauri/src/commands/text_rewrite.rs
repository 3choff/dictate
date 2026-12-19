use crate::providers;
use tauri::AppHandle;

/// Rewrite text using the selected provider and prompting instructions
/// This command loads the provider selection and API key from settings
#[tauri::command]
pub async fn rewrite_text(app: AppHandle, text: String, prompt: String) -> Result<String, String> {
    // Validate inputs
    if text.trim().is_empty() {
        return Err("No text provided".to_string());
    }
    
    // Load settings to get rewrite provider
    super::settings::migrate_settings(&app)?;
    let settings = super::settings::get_settings_sync(&app)?;
    let provider = &settings.rewrite_provider;
    let active_key = crate::services::credentials::required(provider)?;

    // Route to the selected provider
    let result = match provider.as_str() {
        "sambanova" => providers::sambanova::rewrite_text(text, prompt, active_key.to_string()).await,
        "fireworks" => providers::fireworks::rewrite_text(text, prompt, active_key.to_string()).await,
        "gemini-flash-lite" => providers::gemini::rewrite_text(text, prompt, active_key.to_string(), "gemini-3.5-flash-lite".to_string()).await,
        "gemini-flash" => providers::gemini::rewrite_text(text, prompt, active_key.to_string(), "gemini-3.8-flash".to_string()).await,
        "gemini-hydrogen" => providers::gemini::rewrite_text(text, prompt, active_key.to_string(), "gemini-4-hydrogen".to_string()).await,
        "mistral" => providers::mistral::rewrite_text(text, prompt, active_key.to_string()).await,
        "inception" => providers::inception::rewrite_text(text, prompt, active_key.to_string(), "mercury-2").await,
        "inception-mercury-3" => providers::inception::rewrite_text(text, prompt, active_key.to_string(), "mercury-3").await,
        _ => providers::groq::rewrite_text(text, prompt, active_key.to_string()).await,
    };
    
    // Map errors to user-friendly messages
    result.map_err(|e| {
        let error_msg = e.to_string();
        
        // Check for specific error types
        if error_msg.contains("rate limit") || error_msg.contains("429") {
            "Rate limit exceeded. Please wait a moment.".to_string()
        } else if error_msg.contains("network") || error_msg.contains("connection") || error_msg.contains("Connection failed") {
            "Network error. Check your connection.".to_string()
        } else if error_msg.contains("401") || error_msg.contains("unauthorized") {
            "Invalid API key.".to_string()
        } else {
            format!("Text rewrite failed: {}", error_msg)
        }
    })
}
