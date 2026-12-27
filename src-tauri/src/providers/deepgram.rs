use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

// ============================================================================
// Deepgram Streaming Structures
// ============================================================================

#[derive(Debug, Deserialize)]
struct DeepgramAlternative {
    transcript: String,
}

#[derive(Debug, Deserialize)]
struct DeepgramChannel {
    alternatives: Vec<DeepgramAlternative>,
}

#[derive(Debug, Deserialize)]
struct DeepgramMessage {
    #[serde(rename = "type")]
    msg_type: String,
    is_final: Option<bool>,
    speech_final: Option<bool>,
    channel: Option<DeepgramChannel>,
}

// ============================================================================
// Deepgram WebSocket Streaming
// ============================================================================

fn streaming_request(
    provider: &str,
    api_key: &str,
    language: &str,
    smart_format: bool,
    encoding: &str,
) -> Result<
    tokio_tungstenite::tungstenite::handshake::client::Request,
    Box<dyn std::error::Error + Send + Sync>,
> {
    let (host, model) = match provider {
        "deepgram" => ("api.deepgram.com", "nova-3"),
        "greenpt" if language == "multi" => ("api.greenpt.ai", "green-s-pro"),
        "greenpt" => ("api.greenpt.ai", "green-s"),
        _ => return Err("Unsupported speech provider".into()),
    };
    let mut url = format!(
        "wss://{host}/v1/listen?model={model}&language={}&punctuate={smart_format}&smart_format={smart_format}&interim_results=true&encoding={}",
        urlencoding::encode(language),
        urlencoding::encode(encoding)
    );
    if encoding == "linear16" {
        url.push_str("&sample_rate=16000");
    }
    if provider == "deepgram" {
        url.push_str("&endpointing=100");
    }

    let mut request = url.into_client_request()?;
    if provider == "greenpt" {
        request
            .headers_mut()
            .insert("Authorization", format!("Token {api_key}").parse()?);
    } else {
        request.headers_mut().insert(
            "Sec-WebSocket-Protocol",
            format!("token, {api_key}").parse()?,
        );
    }
    Ok(request)
}


/// Start a Deepgram-compatible streaming session.
pub async fn start_streaming(
    provider: &str,
    api_key: String,
    language: String,
    smart_format: bool,
    encoding: Option<String>,
) -> Result<(
    tokio::sync::mpsc::Sender<Vec<u8>>,
    tokio::sync::mpsc::Receiver<String>,
    tokio::sync::mpsc::Receiver<String>,
), Box<dyn std::error::Error + Send + Sync>> {
    
    let request = streaming_request(
        provider,
        &api_key,
        &language,
        smart_format,
        encoding.as_deref().unwrap_or("opus"),
    )?;

    // Connect to WebSocket with authentication
    let (ws_stream, _response) = connect_async(request).await?;
    
    let (mut write, mut read) = ws_stream.split();
    
    // Create channels for communication
    let (audio_tx, mut audio_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(100);
    let (transcript_tx, transcript_rx) = tokio::sync::mpsc::channel::<String>(100);
    let (partial_tx, partial_rx) = tokio::sync::mpsc::channel::<String>(100);
    
    // Spawn task to send audio chunks to Deepgram
    tokio::spawn(async move {
        while let Some(audio_data) = audio_rx.recv().await {
            if audio_data.is_empty() {
                // Empty data means close connection - wait briefly for final transcripts
                tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
                let _ = write.send(Message::Close(None)).await;
                break;
            }
            
            if let Err(_) = write.send(Message::Binary(audio_data)).await {
                break;
            }
        }
    });
    
    // Spawn task to receive transcripts from Deepgram
    let transcript_tx_clone = transcript_tx.clone();
    let partial_tx_clone = partial_tx.clone();
    tokio::spawn(async move {
        while let Some(msg) = read.next().await {
            match msg {
                Ok(Message::Text(text)) => {
                    // Parse Deepgram message
                    if let Ok(dg_msg) = serde_json::from_str::<DeepgramMessage>(&text) {
                        if dg_msg.msg_type == "Results" {
                            if let Some(channel) = dg_msg.channel {
                                if let Some(alt) = channel.alternatives.first() {
                                    let transcript = alt.transcript.trim();
                                    if !transcript.is_empty() {
                                        let is_final = dg_msg.is_final.unwrap_or(false)
                                            || dg_msg.speech_final.unwrap_or(false);
                                        
                                        if is_final {
                                            // Final transcript → committed channel
                                            if let Err(_) = transcript_tx_clone.send(transcript.to_string()).await {
                                                break;
                                            }
                                        } else {
                                            // Interim transcript → partial channel (for overlay)
                                            let _ = partial_tx_clone.send(transcript.to_string()).await;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(Message::Close(_)) => {
                    break;
                }
                Err(_) => {
                    break;
                }
                _ => {}
            }
        }
    });
    
    Ok((audio_tx, transcript_rx, partial_rx))
}

#[cfg(test)]
mod tests {
    use super::streaming_request;

    #[test]
    fn greenpt_routes_credentials_and_multilingual_audio() {
        for (language, model) in [("multi", "green-s-pro"), ("en", "green-s")] {
            let req = streaming_request("greenpt", "fixture", language, true, "linear16").unwrap();
            assert_eq!(req.uri().host(), Some("api.greenpt.ai"));
            assert_eq!(req.headers()["authorization"], "Token fixture");
            assert!(!req.headers().contains_key("sec-websocket-protocol"));
            let query = req.uri().query().unwrap();
            assert!(query.contains(&format!("model={model}&language={language}&")));
            assert!(query.contains("sample_rate=16000"));
            assert!(!query.contains("fixture"));
        }
    }

    #[test]
    fn deepgram_keeps_its_subprotocol_and_endpointing() {
        let req = streaming_request("deepgram", "fixture", "en", false, "opus").unwrap();
        assert_eq!(req.uri().host(), Some("api.deepgram.com"));
        assert_eq!(req.headers()["sec-websocket-protocol"], "token, fixture");
        assert!(!req.headers().contains_key("authorization"));
        let query = req.uri().query().unwrap();
        assert!(query.contains("model=nova-3"));
        assert!(query.contains("endpointing=100"));
        assert!(!query.contains("sample_rate"));
        assert!(streaming_request("unknown", "fixture", "en", true, "opus").is_err());
    }
}
