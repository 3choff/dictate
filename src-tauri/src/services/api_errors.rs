//! Short provider-neutral messages for API failures, including streaming errors.
use std::sync::LazyLock;
static HTTP_STATUS: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(
    r#"(?i)(?:api error|http(?: error)?|status(?: code)?|\"code\")\s*[:=( ]*([45][0-9]{2})\b"#
).expect("valid status regex"));

pub fn friendly(message: &str) -> String {
    let lower = message.to_lowercase();
    let status = HTTP_STATUS.captures(message).and_then(|c| c[1].parse::<u16>().ok());
    let contains = |terms: &[&str]| terms.iter().any(|term| lower.contains(term));
    let text = if contains(&["high demand", "high traffic", "overloaded", "server busy", "model is busy"]) {
        "The service is busy. Please try again shortly."
    } else if contains(&["insufficient_quota", "quota exceeded", "exceeded your current quota", "billing", "payment required", "credit balance", "insufficient credits", "free tier"]) || status == Some(402) {
        "Usage limit reached. Check your API plan or billing."
    } else if status == Some(401) || contains(&["invalid api key", "invalid_api_key", "api_key_invalid", "api key not valid", "unauthorized", "unauthenticated"]) {
        "Invalid API key. Check it in Settings."
    } else if status == Some(403) || contains(&["permission_denied", "access denied", "not authorized to access"]) {
        "Access denied. Check your API key and model access."
    } else if status == Some(429) || contains(&["rate limit", "rate_limit", "too many requests", "resource_exhausted"]) {
        "Too many requests. Please wait a moment and try again."
    } else if matches!(status, Some(408 | 504)) || contains(&["timeout", "timed out", "deadline_exceeded"]) {
        "The request timed out. Please try again."
    } else if matches!(status, Some(502 | 503)) || contains(&["service unavailable", "temporarily unavailable", "\"unavailable\""]) {
        "The service is temporarily unavailable. Please try again shortly."
    } else if status == Some(404) || contains(&["model_not_found", "model not found"]) {
        "This model is unavailable. Choose another model in Settings."
    } else if status == Some(413) || contains(&["context_length_exceeded", "context length", "maximum context", "request too large"]) {
        "The request is too large. Try a shorter selection or recording."
    } else if contains(&["connection", "network", "failed to fetch", "error sending request", "dns", "offline"]) {
        "Could not connect. Check your internet connection and try again."
    } else if contains(&["safety", "content_filter", "content policy"]) {
        "The service could not process this content. Try rephrasing it."
    } else if status == Some(400) || contains(&["invalid_argument", "invalid_request_error"]) {
        "The service could not accept the request. Try another model."
    } else if status.is_some_and(|s| s >= 500) {
        "The service encountered an error. Please try again."
    } else if contains(&["api error", "transcription failed:", "text rewrite failed:", "\"error\":"]) {
        "The service could not complete the request. Please try again."
    } else {
        // Preserve actionable local messages: missing keys, permissions, input method, etc.
        return message.to_owned();
    };
    text.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simplifies_high_demand_http_and_streaming_failures() {
        for input in [
            "Text rewrite failed: API error (503): {\"error\":{\"code\":503,\"message\":\"This model is currently experiencing high demand.\"}}",
            "WebSocket closed (1011): This model is currently experiencing high demand. Please try again later.",
        ] { assert_eq!(friendly(input), "The service is busy. Please try again shortly."); }
    }
    #[test]
    fn handles_common_provider_statuses_without_exposing_raw_payloads() {
        for (input, expected) in [
            ("API error (401): raw", "Invalid API key. Check it in Settings."),
            ("HTTP error: 403", "Access denied. Check your API key and model access."),
            ("API error (429): insufficient_quota", "Usage limit reached. Check your API plan or billing."),
            ("API error (429): raw", "Too many requests. Please wait a moment and try again."),
            ("API error (503): raw", "The service is temporarily unavailable. Please try again shortly."),
            ("Request timeout", "The request timed out. Please try again."),
            ("Connection failed", "Could not connect. Check your internet connection and try again."),
            ("API error (404): raw", "This model is unavailable. Choose another model in Settings."),
            ("API error (413): raw", "The request is too large. Try a shorter selection or recording."),
            ("API error (500): raw", "The service encountered an error. Please try again."),
        ] { assert_eq!(friendly(input), expected); assert_eq!(friendly(expected), expected); }
    }
    #[test]
    fn keeps_local_guidance_and_hides_unknown_api_payloads() {
        let local = "No API key is saved for gemini. Add it in Settings.";
        assert_eq!(friendly(local), local);
        assert_eq!(friendly("API error: {\"error\":\"unknown\"}"), "The service could not complete the request. Please try again.");
    }
}
