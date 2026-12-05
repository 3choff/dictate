//! Native macOS integration. Never compiled for Windows.
use core_foundation::{base::TCFType, boolean::CFBoolean, dictionary::CFDictionary, string::CFString};
use tauri_nspanel::{tauri_panel, WebviewWindowExt};
use enigo::{Direction, Enigo, InputError, InputResult, Key, Keyboard, Settings};
use std::cell::RefCell;
use core_graphics::{event::{CGEvent, CGEventFlags, CGEventTapLocation, EventField},
    event_source::{CGEventSource, CGEventSourceStateID}};

thread_local! {
    // Enigo's CoreGraphics handle is not Send. It is created, used, and dropped
    // on the AppKit thread; only owned requests and results cross threads.
    static INPUT: RefCell<Option<Enigo>> = const { RefCell::new(None) };
}

pub struct MacInput {
    app: tauri::AppHandle,
    modifiers: CGEventFlags,
}

impl MacInput {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app, modifiers: CGEventFlags::empty() }
    }

    fn modifier_flag(code: u16) -> CGEventFlags {
        match code {
            54 | 55 => CGEventFlags::CGEventFlagCommand,
            56 | 60 => CGEventFlags::CGEventFlagShift,
            58 | 61 => CGEventFlags::CGEventFlagAlternate,
            59 | 62 => CGEventFlags::CGEventFlagControl,
            _ => CGEventFlags::empty(),
        }
    }

    fn send_key(code: u16, direction: Direction, flags: CGEventFlags) -> InputResult<()> {
        if crate::providers::gemini_live::trace_enabled() {
            eprintln!("[macOS input trace] keycode={} direction={:?} flags={:?}", code, direction, flags);
        }
        // A private source cannot inherit a previous Unicode event's state or
        // the physical recording shortcut's modifiers. Always send both halves
        // of a click, with an explicitly empty Unicode payload.
        let source = CGEventSource::new(CGEventSourceStateID::Private)
            .map_err(|_| InputError::Simulate("Could not create keyboard source"))?;
        for down in [true, false] {
            if (down && direction == Direction::Release) || (!down && direction == Direction::Press) {
                continue;
            }
            let event = CGEvent::new_keyboard_event(source.clone(), code, down)
                .map_err(|_| InputError::Simulate("Could not create keyboard event"))?;
            event.set_string("");
            event.set_flags(flags);
            event.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, enigo::EVENT_MARKER as i64);
            event.post(CGEventTapLocation::HID);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        Ok(())
    }

    fn dispatch<T: Send + 'static>(
        &self, action: impl FnOnce(&mut Enigo) -> InputResult<T> + Send + 'static,
    ) -> InputResult<T> {
        let run = move || INPUT.with(|cell| {
            let mut input = cell.borrow_mut();
            if input.is_none() {
                *input = Some(Enigo::new(&Settings::default())
                    .map_err(|_| InputError::Simulate("Could not initialize macOS input"))?);
            }
            action(input.as_mut().unwrap())
        });
        if tauri_nspanel::objc2::MainThreadMarker::new().is_some() { return run(); }
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        self.app.run_on_main_thread(move || { let _ = tx.send(run()); })
            .map_err(|_| InputError::Simulate("Could not schedule macOS input"))?;
        rx.recv().map_err(|_| InputError::Simulate("macOS input request was interrupted"))?
    }
}

impl Keyboard for MacInput {
    fn fast_text(&mut self, text: &str) -> InputResult<Option<()>> {
        if text.contains('\0') { return Err(InputError::InvalidInput("Text contains a null byte")); }
        if crate::providers::gemini_live::trace_enabled() {
            eprintln!("[macOS input trace] text_chars={}", text.chars().count());
        }
        let text = text.to_owned();
        self.dispatch(move |_| {
            let source = CGEventSource::new(CGEventSourceStateID::Private)
                .map_err(|_| InputError::Simulate("Could not create text source"))?;
            // Keep UTF-16 payloads small, without splitting surrogate pairs.
            for character in text.chars() {
                if matches!(character, '\n' | '\r' | '\t') {
                    let code = if character == '\t' { 48 } else { 36 };
                    Self::send_key(code, Direction::Click, CGEventFlags::empty())?;
                    continue;
                }
                let mut utf16 = [0u16; 2];
                let payload = character.encode_utf16(&mut utf16);
                for down in [true, false] {
                    let event = CGEvent::new_keyboard_event(source.clone(), 0, down)
                        .map_err(|_| InputError::Simulate("Could not create text event"))?;
                    event.set_string_from_utf16_unchecked(payload);
                    event.set_flags(CGEventFlags::empty());
                    event.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, enigo::EVENT_MARKER as i64);
                    event.post(CGEventTapLocation::HID);
                }
            }
            Ok(Some(()))
        })
    }
    fn key(&mut self, key: Key, direction: Direction) -> InputResult<()> {
        // Layout-dependent key resolution must also stay on AppKit's thread.
        let code = self.dispatch(move |_| u16::try_from(key)
            .map_err(|_| InputError::InvalidInput("Unsupported macOS key")))?;
        self.raw(code, direction)
    }
    fn raw(&mut self, code: u16, direction: Direction) -> InputResult<()> {
        let modifier = Self::modifier_flag(code);
        if direction == Direction::Release { self.modifiers.remove(modifier); }
        else { self.modifiers.insert(modifier); }
        let flags = self.modifiers;
        let result = self.dispatch(move |_| Self::send_key(code, direction, flags));
        if direction == Direction::Click { self.modifiers.remove(modifier); }
        result
    }
}

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: core_foundation::dictionary::CFDictionaryRef) -> bool;
    fn AXUIElementCreateSystemWide() -> core_foundation::base::CFTypeRef;
    fn AXUIElementSetMessagingTimeout(element: core_foundation::base::CFTypeRef, timeout: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: core_foundation::base::CFTypeRef, attribute: core_foundation::string::CFStringRef, value: *mut core_foundation::base::CFTypeRef) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(element: core_foundation::base::CFTypeRef, attribute: core_foundation::string::CFStringRef, parameter: core_foundation::base::CFTypeRef, value: *mut core_foundation::base::CFTypeRef) -> i32;
    fn AXValueGetTypeID() -> core_foundation::base::CFTypeID;
    fn AXValueGetValue(value: core_foundation::base::CFTypeRef, kind: u32, result: *mut std::ffi::c_void) -> bool;
    fn AXValueCreate(kind: u32, value: *const std::ffi::c_void) -> core_foundation::base::CFTypeRef;
}

/// Read the insertion point without activating the destination or changing its
/// selection. AX screen coordinates are logical points with a top-left origin.
pub fn focused_caret_bounds() -> Option<core_graphics::geometry::CGRect> {
    use core_foundation::base::{CFGetTypeID, CFRange, CFType, CFTypeRef};
    use core_graphics::geometry::CGRect;
    unsafe fn owned(value: CFTypeRef) -> Option<CFType> {
        if value.is_null() { None } else { Some(CFType::wrap_under_create_rule(value)) }
    }
    unsafe fn attribute(element: &CFType, name: &str) -> Option<CFType> {
        let mut value = std::ptr::null();
        let status = AXUIElementCopyAttributeValue(element.as_CFTypeRef(), CFString::new(name).as_concrete_TypeRef(), &mut value);
        let value = owned(value);
        if status == 0 { value } else { None }
    }
    unsafe fn bounds(element: &CFType, name: &str, parameter: &CFType) -> Option<CGRect> {
        let mut value = std::ptr::null();
        let status = AXUIElementCopyParameterizedAttributeValue(element.as_CFTypeRef(), CFString::new(name).as_concrete_TypeRef(), parameter.as_CFTypeRef(), &mut value);
        let value = owned(value)?;
        if status != 0 || CFGetTypeID(value.as_CFTypeRef()) != AXValueGetTypeID() { return None; }
        let mut rect = CGRect::default();
        if !AXValueGetValue(value.as_CFTypeRef(), 3, &mut rect as *mut _ as *mut _) { return None; }
        if ![rect.origin.x, rect.origin.y, rect.size.width, rect.size.height].iter().all(|v| v.is_finite()) || rect.size.height <= 0.0 || rect.size.width < 0.0 { return None; }
        Some(rect)
    }
    unsafe fn range_bounds(element: &CFType, range: CFRange) -> Option<CGRect> {
        let parameter = owned(AXValueCreate(4, &range as *const _ as *const _))?;
        bounds(element, "AXBoundsForRange", &parameter)
    }
    // Report changes in detection state, without logging any document text.
    fn report(state: &'static str) {
        static LAST: std::sync::Mutex<Option<&'static str>> = std::sync::Mutex::new(None);
        if let Ok(mut last) = LAST.lock() {
            if *last != Some(state) {
                eprintln!("[macOS overlay caret] {}", state);
                *last = Some(state);
            }
        }
    }
    unsafe {
        if !AXIsProcessTrusted() { report("Accessibility permission unavailable; using window fallback"); return None; }
        let system = owned(AXUIElementCreateSystemWide())?;
        // Do not let an unresponsive destination block dictation indefinitely.
        AXUIElementSetMessagingTimeout(system.as_CFTypeRef(), 0.2);
        let application = attribute(&system, "AXFocusedApplication");
        let element = application.as_ref().and_then(|app| {
            AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), 0.2);
            attribute(app, "AXFocusedUIElement")
        }).or_else(|| attribute(&system, "AXFocusedUIElement"));
        let Some(element) = element else {
            report("No focused Accessibility element; using window fallback");
            return None;
        };
        AXUIElementSetMessagingTimeout(element.as_CFTypeRef(), 0.2);
        if let Some(selection) = attribute(&element, "AXSelectedTextRange") {
            let mut range = CFRange { location: 0, length: 0 };
            if CFGetTypeID(selection.as_CFTypeRef()) == AXValueGetTypeID()
                && AXValueGetValue(selection.as_CFTypeRef(), 4, &mut range as *mut _ as *mut _)
                && range.location >= 0 {
                range.length = 0;
                if let Some(rect) = range_bounds(&element, range) {
                    report("Using insertion-point bounds");
                    return Some(rect);
                }
                // Some editors return an empty rectangle for a zero-length
                // range. Try the following glyph, then the preceding glyph.
                if let Some(mut rect) = range_bounds(&element, CFRange { location: range.location, length: 1 }) {
                    rect.size.width = 0.0;
                    report("Using following-character bounds");
                    return Some(rect);
                }
                if range.location > 0 {
                    if let Some(mut rect) = range_bounds(&element, CFRange { location: range.location - 1, length: 1 }) {
                        rect.origin.x += rect.size.width;
                        rect.size.width = 0.0;
                        report("Using preceding-character bounds");
                        return Some(rect);
                    }
                }
            }
        }
        // Rich-text/WebKit editors can expose opaque text markers instead of
        // integer text ranges. Query their bounds without altering selection.
        if let Some(markers) = attribute(&element, "AXSelectedTextMarkerRange") {
            if let Some(rect) = bounds(&element, "AXBoundsForTextMarkerRange", &markers) {
                report("Using selected-text-marker bounds");
                return Some(rect);
            }
        }
        report("Focused element exposes no usable text bounds; using window fallback");
        None
    }
}

tauri_panel! {
    panel!(DictationPanel {
        config: {
            can_become_key_window: false,
            can_become_main_window: false,
            is_floating_panel: true
        }
    })
}

pub fn ensure_accessibility() -> Result<(), String> {
    if unsafe { AXIsProcessTrusted() } { return Ok(()); }
    // Ask only when an action needs input access, not on every launch.
    let options = CFDictionary::from_CFType_pairs(&[
        (CFString::new("AXTrustedCheckOptionPrompt").as_CFType(), CFBoolean::true_value().as_CFType())
    ]);
    unsafe { AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()); }
    Err("Allow Dictate in System Settings → Privacy & Security → Accessibility, then try again. If running from a terminal, macOS may list that terminal instead.".into())
}

/// Called during setup on AppKit's main thread. Clicking the dictation
/// controls must leave keyboard focus in the text's destination.
pub fn configure_dictation_window(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    use tauri_nspanel::objc2_app_kit::{NSWindowCollectionBehavior, NSWindowStyleMask};
    let panel = window.to_panel::<DictationPanel>()?;
    panel.add_style_mask(NSWindowStyleMask::NonactivatingPanel)
        .map_err(|error| tauri::Error::Anyhow(anyhow::anyhow!(error.to_string())))?;
    panel.set_hides_on_deactivate(false);
    panel.set_accepts_mouse_moved_events(true);
    panel.set_becomes_key_only_if_needed(true);
    panel.set_level(3); // NSFloatingWindowLevel
    panel.set_collection_behavior(NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary);
    Ok(())
}

/// Keep the Settings material consistent with the app's own theme selector,
/// independently of the system appearance and other native windows.
pub fn set_settings_appearance(window: &tauri::WebviewWindow, dark: bool) -> Result<(), String> {
    use tauri_nspanel::objc2_app_kit::{NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSWindow};
    let pointer = window.ns_window().map_err(|error| error.to_string())?;
    unsafe {
        let native = &*(pointer as *const NSWindow);
        let appearance = NSAppearance::appearanceNamed(if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua });
        native.setAppearance(appearance.as_deref());
    }
    Ok(())
}

/// Display a native panel without making it key or activating this app.
/// Tauri's generic show() calls makeKeyAndOrderFront on this runtime version.
pub async fn show_panel_without_focus(window: &tauri::WebviewWindow) -> Result<(), String> {
    use tauri_nspanel::ManagerExt;
    let panel = window.get_webview_panel(window.label())
        .map_err(|error| format!("Native panel unavailable: {:?}", error))?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    window.run_on_main_thread(move || {
        panel.show(); // orderFrontRegardless; never requests key-window status.
        let _ = tx.send(());
    }).map_err(|error| error.to_string())?;
    rx.await.map_err(|error| error.to_string())
}
