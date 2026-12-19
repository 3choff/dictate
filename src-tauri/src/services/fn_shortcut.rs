//! Fn/Globe gestures are modifier events, outside registered global shortcuts.
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager};
use core_graphics::event::{CGEventTap, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventType, CGEventFlags, EventField};
use core_foundation_09::runloop::{CFRunLoop, kCFRunLoopCommonModes, kCFRunLoopDefaultMode};

#[derive(Default)]
struct State {
    enabled: bool,
    push_to_talk: bool,
    down: bool,
    held_recording: bool,
    active: bool,
    running: bool,
}
static STATE: OnceLock<Mutex<State>> = OnceLock::new();
fn shared_state() -> &'static Mutex<State> { STATE.get_or_init(Mutex::default) }

pub fn recording(active: bool) {
    let mut state = shared_state().lock().unwrap();
    state.active = active;
    if !active { state.held_recording = false; }
}

pub fn configure(app: &AppHandle, enabled: bool, push_to_talk: bool) {
    let mut state = shared_state().lock().unwrap();
    state.enabled = enabled;
    state.push_to_talk = push_to_talk;
    if !enabled { state.held_recording = false; }
    if !enabled || state.running { return; }
    state.running = true;
    drop(state);
    let app = app.clone();
    std::thread::spawn(move || {
        let events = vec![CGEventType::FlagsChanged, CGEventType::KeyDown];
        let tap = CGEventTap::new(
            CGEventTapLocation::Session, CGEventTapPlacement::HeadInsertEventTap,
            CGEventTapOptions::Default, events, |_, kind, event| {
                if matches!(kind, CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput) {
                    // The run-loop health check re-enables disabled taps.
                    return None;
                }
                if event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == 100 {
                    return None;
                }
                let mut state = shared_state().lock().unwrap();
                if !state.enabled { return None; }
                let code = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE);
                let mut action = None;
                let mut consume = false;
                if matches!(kind, CGEventType::FlagsChanged) && code == 63 {
                    let down = event.get_flags().contains(CGEventFlags::CGEventFlagSecondaryFn);
                    if down == state.down { return None; }
                    state.down = down;
                    consume = true;
                    if down {
                        if state.active {
                            state.active = false;
                            state.held_recording = false;
                            action = Some("stop-recording");
                        } else {
                            state.active = true;
                            state.held_recording = state.push_to_talk;
                            action = Some("start-recording");
                        }
                    } else if state.held_recording {
                        state.active = false;
                        state.held_recording = false;
                        action = Some("stop-recording");
                    }
                } else if matches!(kind, CGEventType::KeyDown) && code == 49
                    && state.down && state.held_recording
                    && event.get_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT) == 0 {
                    state.held_recording = false;
                    consume = true;
                }
                drop(state);
                if let Some(action) = action {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.emit(action, ());
                    }
                }
                // The crate uses None to pass through, and a Null event to suppress.
                if consume {
                    let suppressed = event.clone();
                    suppressed.set_type(CGEventType::Null);
                    Some(suppressed)
                } else { None }
            },
        );
        match tap {
            Ok(tap) => {
                let source = tap.mach_port.create_runloop_source(0).unwrap();
                let runloop = CFRunLoop::get_current();
                unsafe { runloop.add_source(&source, kCFRunLoopCommonModes); }
                loop {
                    tap.enable();
                    CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, std::time::Duration::from_secs(1), false);
                }
            }
            Err(()) => {
                shared_state().lock().unwrap().running = false;
                let _ = app.emit("fn-shortcut-error",
                    "Allow Accessibility access for Dictate, then select Fn again.");
            }
        }
    });
}
