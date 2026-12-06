//! Native main-application login item (macOS 13+), separate from residency.
use tauri::{AppHandle, Manager};
use tauri_nspanel::objc2::{msg_send, runtime::{AnyClass, AnyObject, Bool}};

#[link(name = "ServiceManagement", kind = "framework")]
extern "C" {}

fn is_bundled() -> bool {
    std::env::current_exe().ok().map(|path| {
        path.ancestors().any(|ancestor| ancestor.extension().is_some_and(|ext| ext == "app"))
    }).unwrap_or(false)
}

/// Must run on AppKit's main thread. No fallback LaunchAgent is registered.
fn native(change: Option<bool>) -> Result<bool, String> {
    if !is_bundled() {
        return if change == Some(true) {
            Err("Launch at login requires the installed Dictate.app in Applications.".into())
        } else { Ok(false) };
    }
    let class = AnyClass::get(c"SMAppService")
        .ok_or("Native launch at login requires macOS 13 or later.")?;
    unsafe {
        let service: *mut AnyObject = msg_send![class, mainAppService];
        if service.is_null() { return Err("Could not access the macOS login item.".into()); }
        let status: usize = msg_send![service, status];
        if let Some(enabled) = change {
            // Do not re-register on launch or override changes in System Settings.
            if (enabled && status != 1 && status != 2) || (!enabled && (status == 1 || status == 2)) {
                let mut error: *mut AnyObject = std::ptr::null_mut();
                let ok: Bool = if enabled {
                    msg_send![service, registerAndReturnError: &mut error]
                } else {
                    msg_send![service, unregisterAndReturnError: &mut error]
                };
                if !ok.as_bool() {
                    let code: isize = if error.is_null() { 0 } else { msg_send![error, code] };
                    return Err(format!("macOS could not {} the login item (error {}). Check System Settings → General → Login Items.",
                        if enabled { "enable" } else { "disable" }, code));
                }
            }
        }
        let status: usize = msg_send![service, status];
        if change == Some(true) && status != 1 {
            return Err("Approve Dictate in System Settings → General → Login Items, then refresh Settings.".into());
        }
        Ok(status == 1)
    }
}

pub async fn update(app: &AppHandle, change: Option<bool>) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let app_handle = app.clone();
    app.run_on_main_thread(move || {
        let result = native(change).and_then(|enabled| {
            // A successful explicit toggle can finish a previously interrupted
            // migration without applying the old saved preference again.
            if change.is_some() { migrate(&app_handle, false)?; }
            Ok(enabled)
        });
        let _ = tx.send(result);
    })
        .map_err(|error| error.to_string())?;
    rx.await.map_err(|error| error.to_string())?
}

/// One-time migration from the old preference. Later launches respect the OS.
pub fn migrate(app: &AppHandle, previously_enabled: bool) -> Result<(), String> {
    if !is_bundled() { return Ok(()); }
    let directory = app.path().app_data_dir().map_err(|error| error.to_string())?;
    let marker = directory.join("native-login-item-migrated");
    if marker.exists() { return Ok(()); }
    let current = native(None)?;
    if previously_enabled && !current { native(Some(true))?; }

    let home = app.path().home_dir().map_err(|error| error.to_string())?;
    for name in ["Dictate.plist", "dictate.plist"] {
        let path = home.join("Library/LaunchAgents").join(name);
        if !path.exists() { continue; }
        let value = plist::Value::from_file(&path).map_err(|error| error.to_string())?;
        let program = value.as_dictionary().and_then(|d| d.get("ProgramArguments"))
            .and_then(plist::Value::as_array).and_then(|args| args.first())
            .and_then(plist::Value::as_string).unwrap_or("");
        // Delete only this app's legacy registration, never an unrelated agent.
        if program.ends_with("/Dictate.app/Contents/MacOS/dictate")
            || program.ends_with("/Dictate/src-tauri/target/debug/dictate")
            || program.ends_with("/Dictate/src-tauri/target/release/dictate") {
            std::fs::remove_file(path).map_err(|error| error.to_string())?;
        }
    }
    std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    std::fs::write(marker, b"1\n").map_err(|error| error.to_string())
}
