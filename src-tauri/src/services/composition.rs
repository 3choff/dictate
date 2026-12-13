//! macOS marked-text bridge. The companion owns the destination IMK client;
//! this process never edits arbitrary text ranges in another application.
use std::{io::{Read, Write}, os::unix::net::UnixStream, path::{Path, PathBuf}, time::Duration};
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;
use core_foundation::{base::{CFType, TCFType}, array::{CFArray, CFArrayRef}, dictionary::CFDictionary,
    string::{CFString, CFStringRef}, url::{CFURL, CFURLRef}};

const INPUT_ID: &str = "com.3choff.inputmethod.DictateLive";
const MODE_ID: &str = "com.3choff.inputmethod.DictateLive.live";

#[derive(Default)]
pub struct CompositionState(pub Mutex<Option<Session>>);
pub struct Session {
    token: String,
    last_partial: String,
    blocked_partial: String,
    blocked_final: String,
}

async fn request(app: &AppHandle, operation: &str, token: Option<&str>, text: &str) -> Result<Value, String> {
    let path = app.path().app_data_dir().map_err(|error| error.to_string())?.join("ime/control.sock");
    let body = json!({
        "operation": operation, "session": token, "text": text,
        "deadline": chrono::Utc::now().timestamp_millis() + 2000,
    });
    tokio::task::spawn_blocking(move || {
        let mut stream = UnixStream::connect(&path).map_err(|_| {
            "Enable and select Dictate Live in the macOS input menu for your text field before dictating.".to_string()
        })?;
        stream.set_read_timeout(Some(Duration::from_secs(2))).map_err(|error| error.to_string())?;
        stream.set_write_timeout(Some(Duration::from_secs(2))).map_err(|error| error.to_string())?;
        let mut data = serde_json::to_vec(&body).map_err(|error| error.to_string())?;
        data.push(b'\n');
        stream.write_all(&data).map_err(|error| error.to_string())?;
        let mut response = String::new();
        stream.take(65536).read_to_string(&mut response).map_err(|error| error.to_string())?;
        let response: Value = serde_json::from_str(&response).map_err(|error| error.to_string())?;
        if let Some(error) = response.get("error").and_then(Value::as_str) {
            return Err(error.to_string());
        }
        Ok(response)
    }).await.map_err(|error| error.to_string())?
}

pub async fn begin(app: &AppHandle) -> Result<String, String> {
    let state = app.state::<CompositionState>();
    let mut active = state.0.lock().await;
    if let Some(previous) = active.take() {
        let _ = request(app, "end", Some(&previous.token), "").await;
    }
    let response = request(app, "begin", None, "").await?;
    let token = response["session"].as_str().ok_or("Input method returned no session")?.to_string();
    *active = Some(Session { token: token.clone(), last_partial: String::new(), blocked_partial: String::new(), blocked_final: String::new() });
    Ok(token)
}

pub async fn owner(app: &AppHandle) -> Result<String, String> {
    app.state::<CompositionState>().0.lock().await.as_ref().map(|session| session.token.clone())
        .ok_or("Start dictation with Dictate Live selected in the destination text field.".into())
}

fn normalized(text: &str) -> String {
    text.chars().filter(|character| character.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

pub async fn update(app: &AppHandle, owner: &str, operation: &str, text: &str) -> Result<(), String> {
    let state = app.state::<CompositionState>();
    let mut active = state.0.lock().await;
    let session = active.as_mut().filter(|session| session.token == owner)
        .ok_or("The live-composition recording session has ended.")?;
    let signature = normalized(text);
    if operation == "partial" {
        if text == session.last_partial || (!signature.is_empty() && (signature == session.blocked_partial || signature == session.blocked_final)) {
            return Ok(());
        }
    }
    let response = request(app, operation, Some(&session.token), text).await;
    let response = match response {
        Ok(value) => value,
        Err(error) => {
            eprintln!("[Live composition] {} failed: {}", operation, error);
            *active = None;
            if operation != "end" {
                if let Some(window) = app.get_webview_window("main") {
                    use tauri::Emitter;
                    let _ = window.emit("live-composition-error", json!({ "owner": owner, "operation": operation, "message": error }));
                }
            }
            return Err(error);
        }
    };
    if response.get("deferred").and_then(Value::as_bool) == Some(true) {
        // A focus transition is temporary. Retain the recording without showing
        // an error or sending editing keys into a non-text destination.
        session.last_partial.clear();
        if operation == "end" { *active = None; }
        return if operation == "clear" {
            Err("No text field is focused; the voice action was skipped.".into())
        } else { Ok(()) };
    }
    if let Some(warning) = response.get("warning").and_then(Value::as_str) {
        use tauri::Emitter;
        let diagnostic = response["diagnostic"].as_str().unwrap_or_default();
        eprintln!("[Live composition] {} skipped: {}", operation, diagnostic);
        session.last_partial.clear();
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.emit("live-composition-warning", json!({ "owner": owner, "message": warning }));
        }
        return Err(warning.to_owned());
    }
    if operation != "partial" && crate::providers::gemini_live::trace_enabled() {
        eprintln!("[Live composition] {} accepted preview_chars={} text_chars={}",
            operation, session.last_partial.chars().count(), text.chars().count());
    }
    match operation {
        "partial" => session.last_partial = text.into(),
        "commit" | "clear" => {
            if !session.last_partial.is_empty() {
                session.blocked_partial = normalized(&session.last_partial);
            }
            if operation == "commit" {
                session.blocked_final = signature;
            }
            session.last_partial.clear();
        }
        "end" => *active = None,
        _ => {}
    }
    Ok(())
}

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    static kTISPropertyInputSourceID: CFStringRef;
    fn TISRegisterInputSource(url: CFURLRef) -> i32;
    fn TISCreateInputSourceList(properties: core_foundation::dictionary::CFDictionaryRef, all: bool) -> CFArrayRef;
    fn TISEnableInputSource(source: core_foundation::base::CFTypeRef) -> i32;
    fn TISSelectInputSource(source: core_foundation::base::CFTypeRef) -> i32;
}

// Registration returning noErr does not guarantee the bundle was recognized.
unsafe fn source_with_id(id: &str) -> Result<CFType, String> {
    let property = CFString::wrap_under_get_rule(kTISPropertyInputSourceID);
    let properties = CFDictionary::from_CFType_pairs(&[(property.as_CFType(), CFString::new(id).as_CFType())]);
    let sources = TISCreateInputSourceList(properties.as_concrete_TypeRef(), true);
    if !sources.is_null() {
        let sources = CFArray::<CFType>::wrap_under_create_rule(sources);
        if let Some(source) = sources.iter().next() { return Ok((*source).clone()); }
    }
    Err("The Dictate Live keyboard mode is not registered with macOS. Try installing Dictate Live again. If it remains unavailable, log out and back in.".into())
}

pub async fn enable(app: &AppHandle) -> Result<(), String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let result = unsafe {
            source_with_id(INPUT_ID).and_then(|parent| {
                let status = TISEnableInputSource(parent.as_CFTypeRef());
                if status != 0 { return Err(format!("macOS could not enable Dictate Live ({}).", status)); }
                let source = source_with_id(MODE_ID)?;
                let enabled = TISEnableInputSource(source.as_CFTypeRef());
                let selected = if enabled == 0 { TISSelectInputSource(source.as_CFTypeRef()) } else { enabled };
                if selected == 0 { Ok(()) } else { Err(format!("macOS could not select Dictate Live ({}). Open System Settings → Keyboard → Text Input → Edit, click +, search for Dictate Live, and click Add. If it is missing, log out and back in once.", selected)) }
            })
        };
        let _ = tx.send(result);
    }).map_err(|error| error.to_string())?;
    rx.await.map_err(|error| error.to_string())?
}

fn copy_bundle(source: &Path, destination: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destination).map_err(|error| error.to_string())?;
    for entry in std::fs::read_dir(source).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = destination.join(entry.file_name());
        if entry.file_type().map_err(|error| error.to_string())?.is_dir() {
            copy_bundle(&entry.path(), &path)?;
        } else {
            std::fs::copy(entry.path(), path).map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

fn bundle_paths(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let mut source = app.path().resource_dir().map_err(|error| error.to_string())?
        .join("target/input-method/Dictate Input.app");
    if cfg!(debug_assertions) && !source.exists() {
        source = PathBuf::from(env!("DICTATE_INPUT_METHOD_BUNDLE"));
    }
    if !source.exists() { return Err("The Dictate Live input-method bundle is missing. Rebuild or reinstall Dictate.".into()); }
    let destination = app.path().home_dir().map_err(|error| error.to_string())?
        .join("Library/Input Methods/Dictate Input.app");
    Ok((source, destination))
}

pub async fn installed(app: &AppHandle) -> Result<bool, String> {
    let (source, destination) = bundle_paths(app)?;
    // A previous version may still be registered after an app update.
    let current = tokio::task::spawn_blocking(move || {
        ["Contents/Info.plist", "Contents/MacOS/DictateInput"].iter().all(|path| {
            matches!((std::fs::read(source.join(path)), std::fs::read(destination.join(path))),
                (Ok(bundled), Ok(installed)) if bundled == installed)
        })
    }).await.map_err(|error| error.to_string())?;
    if !current { return Ok(false); }
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(unsafe { source_with_id(MODE_ID).is_ok() });
    }).map_err(|error| error.to_string())?;
    rx.await.map_err(|error| error.to_string())
}

pub async fn install(app: &AppHandle) -> Result<(), String> {
    if app.state::<CompositionState>().0.lock().await.is_some() {
        return Err("Stop live-composition dictation before installing the input method.".into());
    }
    let (source, destination) = bundle_paths(app)?;
    let target = destination.clone();
    tokio::task::spawn_blocking(move || {
        let id = chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default();
        let staging = target.with_file_name(format!("Dictate Input.{}.installing.app", id));
        copy_bundle(&source, &staging)?;
        let backup = target.with_file_name(format!("Dictate Input.{}.previous.app", id));
        if target.exists() {
            let info = plist::Value::from_file(target.join("Contents/Info.plist")).map_err(|error| error.to_string())?;
            if info.as_dictionary().and_then(|info| info.get("CFBundleIdentifier")).and_then(plist::Value::as_string)  .map(|id| id == INPUT_ID || id == "com.3choff.dictate.inputmethod") != Some(true) {
                return Err("A different app already occupies the input-method destination.".into());
            }
            std::fs::rename(&target, &backup).map_err(|error| error.to_string())?;
        }
        if let Err(error) = std::fs::rename(&staging, &target) {
            if backup.exists() { let _ = std::fs::rename(&backup, &target); }
            return Err(error.to_string());
        }
        if backup.exists() { std::fs::remove_dir_all(backup).map_err(|error| error.to_string())?; }
        // Both processes use an owner-only local socket directory.
        Ok::<(), String>(())
    }).await.map_err(|error| error.to_string())??;
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        use tauri_nspanel::objc2_app_kit::NSRunningApplication;
        use tauri_nspanel::objc2_foundation::NSString;
        // macOS will launch the newly installed helper when the source is selected.
        for application in NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(INPUT_ID)) {
            application.terminate();
        }
        let result = CFURL::from_path(&destination, true).ok_or("Invalid input-method path".to_string())
            .and_then(|url| {
                let status = unsafe { TISRegisterInputSource(url.as_concrete_TypeRef()) };
                if status == 0 { unsafe { source_with_id(MODE_ID).map(|_| ()) } } else { Err(format!("macOS could not register Dictate Live ({}). Log out and back in, then select it in Input Sources.", status)) }
            });
        let _ = tx.send(result);
    }).map_err(|error| error.to_string())?;
    rx.await.map_err(|error| error.to_string())?
}
