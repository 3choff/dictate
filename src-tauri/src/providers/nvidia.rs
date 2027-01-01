use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::OnceLock;

const ENDPOINT: &str = "https://integrate.api.nvidia.com/v1/chat/completions";
static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn request(text: &str, prompt: &str) -> Value {
    json!({
        "model": "thinkingmachines/inkling-2-mini",
        "messages": [
            {"role": "system", "content": prompt},
            {"role": "user", "content": text}
        ],
        "reasoning_effort": "low",
        "max_tokens": 1024,
        "stream": false
    })
}

#[derive(Deserialize)]
struct Response { choices: Vec<Choice> }
#[derive(Deserialize)]
struct Choice { message: Message, finish_reason: Option<String> }
#[derive(Deserialize)]
struct Message { content: Option<String> }

fn final_text(response: Response) -> Result<String, Box<dyn std::error::Error>> {
    let choice = response.choices.into_iter().next().ok_or("No content in response")?;
    if choice.finish_reason.as_deref() == Some("length") {
        return Err("The rewritten text exceeded the output limit. Try a shorter selection.".into());
    }
    // Read only the final answer. Any separate reasoning is ignored.
    let text = choice.message.content.unwrap_or_default();
    if text.trim().is_empty() { return Err("No content in response".into()); }
    Ok(text.trim().to_owned())
}

pub async fn rewrite_text(text: String, prompt: String, api_key: String) -> Result<String, Box<dyn std::error::Error>> {
    if text.trim().is_empty() { return Err("Text is required".into()); }
    if prompt.trim().is_empty() { return Err("Prompt is required".into()); }
    let client = CLIENT.get_or_init(|| reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build().expect("Could not create NVIDIA NIM HTTP client"));
    let response = client.post(ENDPOINT).header("Accept", "application/json").bearer_auth(api_key)
        .json(&request(&text, &prompt)).send().await.map_err(|error| {
            // Do not include request headers or the API key in errors.
            if error.is_timeout() { "Request timeout" } else { "Connection failed - check internet" }
        })?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("API error ({}): {}", status.as_u16(), response.text().await.unwrap_or_default()).into());
    }
    final_text(response.json().await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn documented_request_and_final_answer_handling() {
        let body = request("Text to rewrite", "Fix grammar");
        assert_eq!(body["model"], "thinkingmachines/inkling-2-mini");
        assert_eq!(body["reasoning_effort"], "low");
        assert!(body.get("reasoning_format").is_none());
        assert_eq!(body["max_tokens"], 1024);
        assert_eq!(body["messages"][0]["content"], "Fix grammar");
        assert_eq!(body["messages"][1]["content"], "Text to rewrite");
        assert!(body.get("max_completion_tokens").is_none());
        let response = serde_json::from_value(json!({"choices":[{"finish_reason":"stop", "message":{"content":" Final text ", "reasoning_content":"ignored"}}]})).unwrap();
        assert_eq!(final_text(response).unwrap(), "Final text");
        for value in [json!({"choices":[]}), json!({"choices":[{"finish_reason":"length","message":{"content":"partial"}}]}), json!({"choices":[{"message":{"content":null}}]})] {
            assert!(final_text(serde_json::from_value(value).unwrap()).is_err());
        }
    }
}
