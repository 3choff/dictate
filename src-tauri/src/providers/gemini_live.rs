use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;

// ============================================================================
// Gemini Live Event Parsing
// ============================================================================

#[derive(Default)]
struct GeminiTrace {
    sequence: usize,
    previous_final: Option<String>,
}

impl GeminiTrace {
    fn observe(&mut self, data: &[u8]) {
        if !trace_enabled() { return; }
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) else { return; };
        self.sequence += 1;
        let Some(content) = value.get("serverContent") else {
            eprintln!("[Gemini Live trace] event={} setup_complete={} server_error={}",
                self.sequence, value.get("setupComplete").is_some(), value.get("error").is_some());
            return;
        };
        if parse_gemini_live_message(data).is_none() {
            let fields = content.as_object().map(|object| object.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
            eprintln!("[Gemini Live trace] content_fields={:?}", fields);
        }
        let input = content.get("inputTranscription").and_then(|item| item.get("text")).and_then(|item| item.as_str());
        let interim = content.get("interimInputTranscription").and_then(|item| item.get("text")).and_then(|item| item.as_str());
        let model = content.get("modelTurn").and_then(|item| item.get("parts")).and_then(|item| item.as_array())
            .map(|parts| parts.iter().filter_map(|part| part.get("text").and_then(|text| text.as_str())).collect::<String>());
        let chosen = parse_gemini_live_message(data);
        let (kind, final_text) = match &chosen {
            Some(GeminiLiveEvent::Final(text)) => ("final", Some(text.as_str())),
            Some(GeminiLiveEvent::Interim(_)) => ("interim", None),
            None => ("none", None),
        };
        let (duplicate, extends_previous) = match (self.previous_final.as_deref(), final_text) {
            (Some(previous), Some(current)) => (current == previous, !previous.is_empty() && current.starts_with(previous)),
            _ => (false, false),
        };
        let common_prefix_chars = match (self.previous_final.as_deref(), final_text) {
            (Some(previous), Some(current)) => previous.chars().zip(current.chars()).take_while(|(a, b)| a == b).count(),
            _ => 0,
        };
        eprintln!("[Gemini Live trace] event={} selected={} input_chars={} interim_chars={} model_chars={} turn_complete={} input_finished={:?} duplicate_final={} extends_previous_final={} common_prefix_chars={}",
            self.sequence, kind, input.map(|text| text.chars().count()).unwrap_or(0),
            interim.map(|text| text.chars().count()).unwrap_or(0),
            model.as_ref().map(|text| text.chars().count()).unwrap_or(0),
            content.get("turnComplete").and_then(|flag| flag.as_bool()).unwrap_or(false),
            content.get("inputTranscription").and_then(|item| item.get("finished")).and_then(|flag| flag.as_bool()),
            duplicate, extends_previous, common_prefix_chars);
        if let Some(text) = final_text { self.previous_final = Some(text.to_owned()); }
    }
}

pub(crate) fn trace_enabled() -> bool {
    cfg!(debug_assertions) || std::env::var("DICTATE_GEMINI_TRACE").as_deref() == Ok("1")
}

enum GeminiLiveEvent {
    Interim(String),
    Final(String),
}

/// Keep the last spoken hypothesis with its final result. SMART may consume
/// editing words and return an unchanged/revised cumulative draft instead.
pub struct GeminiFinal {
    pub text: String,
    pub last_interim: Option<String>,
    pub command_candidate: Option<String>,
}

// One queue preserves the server's order through native composition updates.
pub enum GeminiUpdate {
    Interim(String),
    Final(GeminiFinal),
    Unfinalized(String, Option<String>),
    Error(String),
}

fn starts_utterance(data: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) else { return false; };
    value.pointer("/voiceActivity/voiceActivityType").and_then(|value| value.as_str()) == Some("ACTIVITY_START")
        || value.pointer("/voiceActivityDetectionSignal/vadSignalType").and_then(|value| value.as_str()) == Some("VAD_SIGNAL_TYPE_SOS")
}

fn remember_command(candidate: &mut Option<String>, text: &str, commands: &crate::voice_commands::VoiceCommands) {
    if let Some(phrase) = commands.reconstruct_command(text).filter(|phrase|
        crate::voice_commands::process_voice_commands(phrase, commands).had_key_action) {
        *candidate = Some(phrase);
    } else if !commands.is_command_prefix(text) {
        // A longer non-command sentence supersedes an earlier partial match.
        *candidate = None;
    }
}

fn server_error(data: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(data).ok()?;
    let error = value.get("error")?;
    let message = error.get("message").and_then(|message| message.as_str())
        .or_else(|| error.as_str()).unwrap_or("Please try again later.");
    Some(format!("Gemini could not complete transcription. {}", message))
}

fn finished_turn(data: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) else { return false; };
    value.pointer("/serverContent/turnComplete").and_then(|value| value.as_bool()) == Some(true)
        || value.pointer("/serverContent/generationComplete").and_then(|value| value.as_bool()) == Some(true)
}

fn completed_without_text(data: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) else { return false; };
    let Some(content) = value.get("serverContent") else { return false; };
    content.get("turnComplete").and_then(|value| value.as_bool()) == Some(true)
        || content.pointer("/interimInputTranscription/finished").and_then(|value| value.as_bool()) == Some(true)
        || content.get("inputTranscription").filter(|value| value.is_object()).map(|input| {
            input.get("text").is_none()
                && input.get("finished").and_then(|value| value.as_bool()) != Some(false)
        }).unwrap_or(false)
}

fn parse_gemini_live_message(data: &[u8]) -> Option<GeminiLiveEvent> {
    let text = std::str::from_utf8(data).ok()?;
    let v: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
    
    if let Some(server_content) = v.get("serverContent") {
        // 1. Check for finalized transcription (inputTranscription)
        if let Some(input_transcription) = server_content.get("inputTranscription") {
            if let Some(final_text) = input_transcription.get("text").and_then(|t| t.as_str()) {
                let trimmed = final_text.trim();
                if !trimmed.is_empty() {
                    return Some(GeminiLiveEvent::Final(trimmed.to_string()));
                }
            }
        }
        
        // 2. Check for interim live transcription (interimInputTranscription)
        if let Some(interim) = server_content.get("interimInputTranscription") {
            if let Some(interim_text) = interim.get("text").and_then(|t| t.as_str()) {
                let trimmed = interim_text.trim();
                if !trimmed.is_empty() {
                    return Some(GeminiLiveEvent::Interim(trimmed.to_string()));
                }
            }
        }
        
        // 3. Check for modelTurn (fallback for multimodal content)
        if let Some(model_turn) = server_content.get("modelTurn") {
            if let Some(parts) = model_turn.get("parts").and_then(|p| p.as_array()) {
                let mut combined = String::new();
                for part in parts {
                    if let Some(t) = part.get("text").and_then(|s| s.as_str()) {
                        combined.push_str(t);
                    }
                }
                let trimmed = combined.trim();
                if !trimmed.is_empty() {
                    if server_content.get("turnComplete").and_then(|t| t.as_bool()).unwrap_or(false) {
                        return Some(GeminiLiveEvent::Final(trimmed.to_string()));
                    } else {
                        return Some(GeminiLiveEvent::Interim(trimmed.to_string()));
                    }
                }
            }
        }
    }
    
    None
}

// ============================================================================
// Gemini Live WebSocket Streaming
// ============================================================================

/// Start Gemini Live streaming session
/// Connects to Gemini BidiGenerateContent WebSocket and returns channels for audio and transcription
pub async fn start_streaming(
    api_key: String,
    model: &'static str,
    language: Option<String>,
    smart_transcription: Option<bool>,
    push_to_talk: bool,
) -> Result<(
    tokio::sync::mpsc::Sender<Vec<u8>>,
    tokio::sync::mpsc::Receiver<GeminiUpdate>,
), Box<dyn std::error::Error + Send + Sync>> {
    
    // WebSocket endpoint for BidiGenerateContent
    let url = format!(
        "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent?key={}",
        urlencoding::encode(&api_key)
    );
    
    let request = url.into_client_request()?;
    let (ws_stream, _response) = connect_async(request).await?;
    let (mut write, mut read) = ws_stream.split();
    
    let mode = if smart_transcription.unwrap_or(true) {
        "SMART"
    } else {
        "VERBATIM"
    };

    if trace_enabled() {
        eprintln!("[Gemini Live trace] setup model={} mode={} endpointing={} insertion=append",
            model, mode, if push_to_talk { "manual" } else { "server" });
    }

    // Send initial setup message to initialize the session
    let mut setup_msg = serde_json::json!({
        "setup": {
            "model": format!("models/{}", model),
            "generationConfig": {
                "responseModalities": ["TEXT"]
            },
            "inputAudioTranscription": {
                "mode": mode,
                "languageCodes": language.as_ref().into_iter().collect::<Vec<_>>()
            }
        }
    });
    
    if push_to_talk {
        setup_msg["setup"]["realtimeInputConfig"] = serde_json::json!({
            "automaticActivityDetection": { "disabled": true }
        });
    }

    write.send(Message::Text(serde_json::to_string(&setup_msg)?)).await?;
    // Activity markers and audio are valid only after server setup succeeds.
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        while let Some(message) = read.next().await {
            let data = match message? {
                Message::Text(text) => text.into_bytes(),
                Message::Binary(data) => data,
                Message::Close(_) => return Err("Gemini closed during setup".to_string().into()),
                _ => continue,
            };
            if let Some(error) = server_error(&data) {
                return Err(error.into());
            }
            let response: serde_json::Value = serde_json::from_slice(&data)?;
            if response.get("setupComplete").is_some() {
                return Ok::<(), Box<dyn std::error::Error + Send + Sync>>(());
            }
        }
        Err("Gemini disconnected during setup".to_string().into())
    }).await.map_err(|_| "Gemini setup timed out")??;

    if push_to_talk {
        let start = serde_json::json!({ "realtimeInput": { "activityStart": {} } });
        write.send(Message::Text(start.to_string())).await?;
    }

    
    // Create channels for communication
    let (audio_tx, mut audio_rx) = tokio::sync::mpsc::channel::<Vec<u8>>(100);
    let (transcript_tx, transcript_rx) = tokio::sync::mpsc::channel::<GeminiUpdate>(100);
    
    let stopping = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let sender_stopping = stopping.clone();
    let (read_done_tx, read_done_rx) = tokio::sync::oneshot::channel::<()>();

    // Spawn task to send audio chunks to Gemini Live
    tokio::spawn(async move {
        while let Some(audio_data) = audio_rx.recv().await {
            if audio_data.is_empty() {
                sender_stopping.store(true, std::sync::atomic::Ordering::SeqCst);
                if trace_enabled() { eprintln!("[Gemini Live stop] requesting final transcript"); }
                let end = if push_to_talk {
                    serde_json::json!({ "realtimeInput": { "activityEnd": {} } })
                } else {
                    serde_json::json!({ "realtimeInput": { "audioStreamEnd": true } })
                };
                let _ = write.send(Message::Text(end.to_string())).await;
                // Keep reading until the final turn completes, not a fixed delay.
                if tokio::time::timeout(std::time::Duration::from_secs(8), read_done_rx).await.is_err() {
                    eprintln!("[Gemini Live stop] timed out waiting for final transcript");
                }
                let _ = write.send(Message::Close(None)).await;
                break;
            }
            
            let base64_audio = base64::engine::general_purpose::STANDARD.encode(&audio_data);
            let input_msg = serde_json::json!({
                "realtimeInput": {
                    "mediaChunks": [
                        {
                            "mimeType": "audio/pcm;rate=16000",
                            "data": base64_audio
                        }
                    ]
                }
            });
            
            if let Ok(json_str) = serde_json::to_string(&input_msg) {
                if let Err(_) = write.send(Message::Text(json_str)).await {
                    break;
                }
            }
        }
    });
    
    // Spawn task to receive real-time transcripts from Gemini Live
    let transcript_tx_clone = transcript_tx.clone();

    
    tokio::spawn(async move {
        let mut trace = GeminiTrace::default();
        let mut last_interim = None;
        let mut last_final = String::new();
        let commands = crate::voice_commands::VoiceCommands::new_with_language(language.as_deref().unwrap_or("en"));
        let mut command_candidate = None;
        let mut failure = None;
        while let Some(msg) = read.next().await {
            let turn_finished = match &msg {
                Ok(Message::Text(text)) => finished_turn(text.as_bytes()),
                Ok(Message::Binary(data)) => finished_turn(data),
                _ => false,
            };
            let api_error = match &msg {
                Ok(Message::Text(text)) => server_error(text.as_bytes()),
                Ok(Message::Binary(data)) => server_error(data),
                _ => None,
            };
            if let Some(error) = api_error {
                failure = Some(error);
                break;
            }
            match msg {
                Ok(Message::Binary(bin)) => {
                    trace.observe(&bin);
                    if starts_utterance(&bin) {
                        if smart_transcription.unwrap_or(true) && command_candidate.is_some() {
                            let _ = transcript_tx_clone.send(GeminiUpdate::Final(GeminiFinal {
                                text: last_final.clone(), last_interim: last_interim.take(),
                                command_candidate: command_candidate.take(),
                            })).await;
                        }
                        last_interim = None;
                    }
                    if let Some(event) = parse_gemini_live_message(&bin) {
                        match event {
                            GeminiLiveEvent::Interim(interim_text) => {
                                remember_command(&mut command_candidate, &interim_text, &commands);
                                last_interim = Some(interim_text.clone());
                                let _ = transcript_tx_clone.send(GeminiUpdate::Interim(interim_text)).await;
                            }
                            GeminiLiveEvent::Final(final_text) => {
                                last_final = final_text.clone();
                                let _ = transcript_tx_clone.send(GeminiUpdate::Final(GeminiFinal {
                                    text: final_text, last_interim: last_interim.take(),
                                    command_candidate: command_candidate.take(),
                                })).await;
                            }
                        }
                    }
                    if completed_without_text(&bin) && smart_transcription.unwrap_or(true) && command_candidate.is_some() {
                        // SMART may consume an editing command and omit its
                        // empty final text. Keep the previous snapshot so the
                        // consumer can run the pending local command once.
                        if trace_enabled() { eprintln!("[Gemini Live trace] command-only completion"); }
                        let _ = transcript_tx_clone.send(GeminiUpdate::Final(GeminiFinal {
                            text: last_final.clone(), last_interim: last_interim.take(),
                            command_candidate: command_candidate.take(),
                        })).await;
                    }
                }
                Ok(Message::Text(text)) => {
                    trace.observe(text.as_bytes());
                    if starts_utterance(text.as_bytes()) {
                        if smart_transcription.unwrap_or(true) && command_candidate.is_some() {
                            let _ = transcript_tx_clone.send(GeminiUpdate::Final(GeminiFinal {
                                text: last_final.clone(), last_interim: last_interim.take(),
                                command_candidate: command_candidate.take(),
                            })).await;
                        }
                        last_interim = None;
                    }
                    if let Some(event) = parse_gemini_live_message(text.as_bytes()) {
                        match event {
                            GeminiLiveEvent::Interim(interim_text) => {
                                remember_command(&mut command_candidate, &interim_text, &commands);
                                last_interim = Some(interim_text.clone());
                                let _ = transcript_tx_clone.send(GeminiUpdate::Interim(interim_text)).await;
                            }
                            GeminiLiveEvent::Final(final_text) => {
                                last_final = final_text.clone();
                                let _ = transcript_tx_clone.send(GeminiUpdate::Final(GeminiFinal {
                                    text: final_text, last_interim: last_interim.take(),
                                    command_candidate: command_candidate.take(),
                                })).await;
                            }
                        }
                    }
                    if completed_without_text(text.as_bytes()) && smart_transcription.unwrap_or(true) && command_candidate.is_some() {
                        if trace_enabled() { eprintln!("[Gemini Live trace] command-only completion"); }
                        let _ = transcript_tx_clone.send(GeminiUpdate::Final(GeminiFinal {
                            text: last_final.clone(), last_interim: last_interim.take(),
                            command_candidate: command_candidate.take(),
                        })).await;
                    }
                }
                Ok(Message::Close(frame)) => {
                    if let Some(frame) = frame {
                        let code = u16::from(frame.code);
                        if code != 1000 && code != 1001 {
                            let reason = frame.reason.trim();
                            failure = Some(if reason.is_empty() {
                                format!("Gemini closed the connection ({}). Please try again.", code)
                            } else {
                                format!("Gemini closed the connection ({}). {}", code, reason)
                            });
                        }
                    }
                    break;
                }
                Err(e) => {
                    eprintln!("[Gemini Live WS] Receive error: {:?}", e);
                    failure = Some("The connection to Gemini was interrupted. Please try again.".to_string());
                    break;
                }
                _ => {}
            }
            if stopping.load(std::sync::atomic::Ordering::SeqCst) && turn_finished {
                break;
            }
        }
        if let Some(message) = &failure {
            eprintln!("[Gemini Live WS] {}", message);
        }
        // An interrupted stream must not silently discard the visible preview.
        if let Some(text) = last_interim.filter(|text| !text.trim().is_empty()) {
            let _ = transcript_tx_clone.send(GeminiUpdate::Unfinalized(text, failure)).await;
        } else if let Some(message) = failure {
            let _ = transcript_tx_clone.send(GeminiUpdate::Error(message)).await;
        }
        let _ = read_done_tx.send(());
    });
    
    Ok((audio_tx, transcript_rx))
}
