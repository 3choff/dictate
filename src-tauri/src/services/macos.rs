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

// Native playback avoids WebKit restarting/interruption of HTML audio when
// microphone capture switches the underlying macOS audio session.
thread_local! {
    static AUDIO_CUES: RefCell<Option<[tauri_nspanel::objc2::rc::Retained<tauri_nspanel::objc2_app_kit::NSSound>; 2]>> =
        const { RefCell::new(None) };
}

pub async fn play_audio_cue(app: &tauri::AppHandle, cue: &str) -> Result<f64, String> {
    let index = match cue {
        "start" => 0,
        "stop" => 1,
        _ => return Err("Unknown audio cue".into()),
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        use tauri_nspanel::{objc2::AnyThread, objc2_app_kit::NSSound, objc2_foundation::NSData};
        let result = AUDIO_CUES.with(|cached| {
            let mut cached = cached.borrow_mut();
            if cached.is_none() {
                let start = NSData::with_bytes(include_bytes!("../../assets/audio/beep.mp3"));
                let stop = NSData::with_bytes(include_bytes!("../../assets/audio/clack.mp3"));
                *cached = Some([
                    NSSound::initWithData(NSSound::alloc(), &start).ok_or("Unable to decode start cue")?,
                    NSSound::initWithData(NSSound::alloc(), &stop).ok_or("Unable to decode stop cue")?,
                ]);
            }
            let sounds = cached.as_ref().ok_or("Audio cues are unavailable")?;
            for sound in sounds { sound.stop(); }
            let sound = &sounds[index];
            sound.setLoops(false);
            if !sound.play() { return Err("Unable to play audio cue".to_string()); }
            Ok((sound.duration() * 1000.0).clamp(0.0, 2000.0))
        });
        let _ = tx.send(result);
    }).map_err(|error| error.to_string())?;
    rx.await.map_err(|error| error.to_string())?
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
    fn AXUIElementCreateApplication(pid: i32) -> core_foundation::base::CFTypeRef;
    fn AXUIElementCreateSystemWide() -> core_foundation::base::CFTypeRef;
    fn AXUIElementSetAttributeValue(element: core_foundation::base::CFTypeRef, attribute: core_foundation::string::CFStringRef, value: core_foundation::base::CFTypeRef) -> i32;
    fn AXUIElementGetPid(element: core_foundation::base::CFTypeRef, pid: *mut i32) -> i32;
    fn AXUIElementSetMessagingTimeout(element: core_foundation::base::CFTypeRef, timeout: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: core_foundation::base::CFTypeRef, attribute: core_foundation::string::CFStringRef, value: *mut core_foundation::base::CFTypeRef) -> i32;
    fn AXUIElementCopyParameterizedAttributeValue(element: core_foundation::base::CFTypeRef, attribute: core_foundation::string::CFStringRef, parameter: core_foundation::base::CFTypeRef, value: *mut core_foundation::base::CFTypeRef) -> i32;
    fn AXValueGetTypeID() -> core_foundation::base::CFTypeID;
    fn AXValueGetValue(value: core_foundation::base::CFTypeRef, kind: u32, result: *mut std::ffi::c_void) -> bool;
    fn AXValueCreate(kind: u32, value: *const std::ffi::c_void) -> core_foundation::base::CFTypeRef;
}

pub fn frontmost_application_pid() -> Option<i32> {
    tauri_nspanel::objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()
        .map(|application| application.processIdentifier())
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
    unsafe fn element_rect(element: &CFType) -> Option<CGRect> {
        let position = attribute(element, "AXPosition")?;
        let size = attribute(element, "AXSize")?;
        if CFGetTypeID(position.as_CFTypeRef()) != AXValueGetTypeID()
            || CFGetTypeID(size.as_CFTypeRef()) != AXValueGetTypeID() { return None; }
        let mut rect = CGRect::default();
        if !AXValueGetValue(position.as_CFTypeRef(), 1, &mut rect.origin as *mut _ as *mut _)
            || !AXValueGetValue(size.as_CFTypeRef(), 2, &mut rect.size as *mut _ as *mut _) { return None; }
        Some(rect)
    }
    unsafe fn usable_caret(element: &CFType, rect: &CGRect) -> bool {
        // Some editors return an entire line/page for a zero-length range.
        if rect.size.width > rect.size.height * 2.0 { return false; }
        let window = attribute(element, "AXWindow").and_then(|window| element_rect(&window));
        let field = element_rect(element);
        [window, field].into_iter().flatten().all(|area| {
            rect.origin.x >= area.origin.x - 1.0
                && rect.origin.y >= area.origin.y - 1.0
                && rect.origin.x <= area.origin.x + area.size.width + 1.0
                && rect.origin.y + rect.size.height <= area.origin.y + area.size.height + 1.0
        })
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
        let application = attribute(&system, "AXFocusedApplication").or_else(|| {
            tauri_nspanel::objc2_app_kit::NSWorkspace::sharedWorkspace().frontmostApplication()
                .and_then(|app| owned(AXUIElementCreateApplication(app.processIdentifier())))
        });
        if let Some(app) = &application {
            // Electron's documented assistive-technology handshake exposes its
            // web input tree. Other applications can return attribute-unsupported.
            static ENABLED_APPS: std::sync::Mutex<Vec<i32>> = std::sync::Mutex::new(Vec::new());
            let mut pid = 0;
            if AXUIElementGetPid(app.as_CFTypeRef(), &mut pid) == 0 {
                if let Ok(mut enabled) = ENABLED_APPS.lock() {
                    if !enabled.contains(&pid) {
                        AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), 0.2);
                        AXUIElementSetAttributeValue(
                            app.as_CFTypeRef(), CFString::new("AXManualAccessibility").as_concrete_TypeRef(),
                            CFBoolean::true_value().as_CFTypeRef(),
                        );
                        enabled.push(pid);
                    }
                }
            }
        }
        let element = application.as_ref().and_then(|app| {
            AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), 0.2);
            attribute(app, "AXFocusedUIElement")
        }).or_else(|| attribute(&system, "AXFocusedUIElement"));
        let Some(element) = element else {
            report("No focused Accessibility element; using window fallback");
            return None;
        };
        AXUIElementSetMessagingTimeout(element.as_CFTypeRef(), 0.2);
        let mut empty_insertion = false;
        if let Some(selection) = attribute(&element, "AXSelectedTextRange") {
            let mut range = CFRange { location: 0, length: 0 };
            if CFGetTypeID(selection.as_CFTypeRef()) == AXValueGetTypeID()
                && AXValueGetValue(selection.as_CFTypeRef(), 4, &mut range as *mut _ as *mut _)
                && range.location >= 0 {
                // Chromium can expose a newline as the only character of an
                // empty contenteditable and return its whole line for a caret.
                // Confirm emptiness before accepting that broader rectangle.
                if range.location == 0 && range.length == 0 {
                    let count = attribute(&element, "AXNumberOfCharacters")
                        .and_then(|value| value.downcast::<core_foundation::number::CFNumber>())
                        .and_then(|number| number.to_i64());
                    if matches!(count, Some(0 | 1)) {
                        empty_insertion = attribute(&element, "AXValue")
                            .and_then(|value| value.downcast::<CFString>())
                            .is_some_and(|value| value.to_string().trim().is_empty());
                    }
                }
                range.length = 0;
                if let Some(rect) = range_bounds(&element, range).filter(|rect| usable_caret(&element, rect)) {
                    report("Using insertion-point bounds");
                    return Some(rect);
                }
                // Some editors return an empty rectangle for a zero-length
                // range. Try the following glyph, then the preceding glyph.
                if let Some(mut rect) = range_bounds(&element, CFRange { location: range.location, length: 1 }).filter(|rect| usable_caret(&element, rect)) {
                    rect.size.width = 0.0;
                    report("Using following-character bounds");
                    return Some(rect);
                }
                if range.location > 0 {
                    if let Some(mut rect) = range_bounds(&element, CFRange { location: range.location - 1, length: 1 }).filter(|rect| usable_caret(&element, rect)) {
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
            if let Some(mut rect) = bounds(&element, "AXBoundsForTextMarkerRange", &markers) {
                if empty_insertion {
                    rect.size.width = 0.0;
                }
                if usable_caret(&element, &rect) {
                    report("Using selected-text-marker bounds");
                    return Some(rect);
                }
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

pub fn accessibility_trusted() -> bool { unsafe { AXIsProcessTrusted() } }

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
    install_active_glass_appearance(panel.as_panel());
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

/// The panel leaves another app active so dictation keeps its destination.
/// In that state NSCursor::set can update only our local cursor. Allow the
/// current process to set the displayed cursor just for this call.
pub fn set_panel_cursor(window: &tauri_nspanel::objc2_app_kit::NSWindow, pointer: bool) {
    use core_foundation::{base::CFTypeRef, bundle::CFBundle, string::CFStringRef};
    use tauri_nspanel::objc2_app_kit::{NSApplication, NSCursor, NSEvent, NSWindow};

    let Some(mtm) = tauri_nspanel::objc2::MainThreadMarker::new() else { return };
    if !window.isVisible() || window.windowNumber() !=
        NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(NSEvent::mouseLocation(), 0, mtm)
    {
        return;
    }
    let cursor = if pointer { NSCursor::pointingHandCursor() } else { NSCursor::arrowCursor() };
    if NSApplication::sharedApplication(mtm).isActive() {
        cursor.set();
        return;
    }

    // These CoreGraphics symbols are private. Resolve them optionally so
    // macOS versions without them can still use ordinary AppKit cursors.
    type MainConnection = unsafe extern "C" fn() -> i32;
    type SetProperty = unsafe extern "C" fn(i32, i32, CFStringRef, CFTypeRef) -> i32;
    static API: std::sync::OnceLock<Option<(MainConnection, SetProperty)>> = std::sync::OnceLock::new();
    let api = API.get_or_init(|| {
        let bundle = CFBundle::bundle_with_identifier(CFString::new("com.apple.CoreGraphics"))?;
        let main = bundle.function_pointer_for_name(CFString::new("CGSMainConnectionID"));
        let set = bundle.function_pointer_for_name(CFString::new("CGSSetConnectionProperty"));
        if main.is_null() || set.is_null() {
            return None;
        }
        // SAFETY: The symbols above use the respective CoreGraphics C signatures.
        Some(unsafe {
            (std::mem::transmute::<*const _, MainConnection>(main),
             std::mem::transmute::<*const _, SetProperty>(set))
        })
    });
    let Some((main, set)) = api else {
        cursor.set();
        return;
    };
    let connection = unsafe { main() };
    let key = CFString::from_static_string("SetsCursorInBackground");
    let enable = |enabled: bool| unsafe {
        set(connection, connection, key.as_concrete_TypeRef(), CFBoolean::from(enabled).as_CFTypeRef())
    };
    let enabled = enable(true) == 0;
    cursor.set();
    if enabled {
        enable(false);
    }
}

/// NSGlassEffectView follows the window's visual activation independently of
/// its theme. These private AppKit queries control that visual state only.
/// Install overrides on DictationPanel, preserving its non-key input behavior.
/// Check selector availability to tolerate macOS versions that lack a query.
fn install_active_glass_appearance(panel: &tauri_nspanel::objc2_app_kit::NSPanel) {
    use tauri_nspanel::objc2::{
        runtime::{AnyObject, Bool, Imp, Sel}, sel,
    };

    unsafe extern "C-unwind" fn active_appearance(_: &AnyObject, _: Sel) -> Bool {
        Bool::YES
    }

    let class = panel.class();
    let implementation: unsafe extern "C-unwind" fn(&AnyObject, Sel) -> Bool = active_appearance;
    // Objective-C erases the signature of method implementations to Imp.
    let implementation: Imp = unsafe { std::mem::transmute(implementation) };
    for selector in [
        sel!(_hasActiveAppearance),
        sel!(_hasActiveAppearanceIgnoringKeyFocus),
        sel!(_hasKeyAppearance),
    ] {
        if let Some(method) = class.instance_method(selector) {
            // Keep the signature of the inherited AppKit method. class_addMethod
            // adds an override to our panel class and leaves AppKit classes alone.
            // A second panel reuses the overrides installed for the first one.
            unsafe {
                tauri_nspanel::objc2::ffi::class_addMethod(
                    class as *const _ as *mut _,
                    selector,
                    implementation,
                    tauri_nspanel::objc2::ffi::method_getTypeEncoding(method),
                );
            }
        }
    }
}

/// Install the AppKit backdrop for a custom window.
pub fn apply_window_material(
    window: &tauri::WebviewWindow,
    dark: bool,
    radius: f64,
) -> Result<(), String> {
    use window_vibrancy::{
        apply_liquid_glass, apply_vibrancy, Error, LiquidGlassOptions, NSGlassEffectViewStyle,
        NSVisualEffectMaterial, NSVisualEffectState,
    };

    let glass = LiquidGlassOptions::new(NSGlassEffectViewStyle::Regular).radius(radius);
    match apply_liquid_glass(window, glass) {
        Err(Error::UnsupportedPlatformVersion(_)) => apply_vibrancy(
            window, NSVisualEffectMaterial::Popover,
            Some(NSVisualEffectState::Active), Some(radius),
        ),
        result => result,
    }
    .map_err(|error| error.to_string())?;

    use tauri_nspanel::NSView;
    let pointer = window.ns_view().map_err(|error| error.to_string())?;
    let host = unsafe { &*(pointer as *const NSView) };
    let effect = window_material_view(host).ok_or("Missing window material")?;
    host.setWantsLayer(true);
    if matches!(window.label(), "main" | "transcript_overlay" | "error_overlay" | "tray_menu" | "settings") {
        update_panel_material_bounds(host, &effect, host.bounds(), radius);
    } else {
        host.layer().ok_or("Missing material clip layer")?.setMasksToBounds(true);
        size_clipped_material(host, &effect, radius);
    }
    set_settings_appearance(window, dark)
}

pub fn size_clipped_material(clip: &tauri_nspanel::NSView, effect: &tauri_nspanel::NSView, radius: f64) {
    if let Some(layer) = clip.layer() {
        layer.setCornerRadius(radius);
    }
    let pixel = 1.0 / clip.window().map_or(1.0, |window| window.backingScaleFactor());
    let mut frame = clip.bounds();
    frame.origin.x -= pixel;
    frame.origin.y -= pixel;
    frame.size.width += 2.0 * pixel;
    frame.size.height += 2.0 * pixel;
    effect.setFrame(frame);
    unsafe {
        let _: () = tauri_nspanel::objc2::msg_send![effect, setCornerRadius: radius + pixel];
    }
}

/// Keep the backdrop directly in the window content view. A shape mask on
/// that common parent follows the pill/bubble without adding a compositing group.
pub fn update_panel_material_bounds(
    host: &tauri_nspanel::NSView,
    effect: &tauri_nspanel::NSView,
    frame: tauri_nspanel::objc2_foundation::NSRect,
    radius: f64,
) {
    use tauri_nspanel::objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
    use core_graphics::geometry::{CGRect, CGPoint, CGSize, CGAffineTransform};
    unsafe extern "C" {
        fn CGPathCreateWithRoundedRect(
            rect: CGRect, corner_width: f64, corner_height: f64,
            transform: *const CGAffineTransform,
        ) -> *const std::ffi::c_void;
    }

    let pixel = 1.0 / host.window().map_or(1.0, |window| window.backingScaleFactor());
    let mut backdrop = frame;
    backdrop.origin.x -= pixel;
    backdrop.origin.y -= pixel;
    backdrop.size.width += 2.0 * pixel;
    backdrop.size.height += 2.0 * pixel;
    // The web spring owns motion; prevent Core Animation from adding its own
    // trailing interpolation to the glass frame or clipping path.
    unsafe {
        let _: () = msg_send![class!(CATransaction), begin];
        let _: () = msg_send![class!(CATransaction), setDisableActions: true];
    }
    effect.setAutoresizingMask(tauri_nspanel::objc2_app_kit::NSAutoresizingMaskOptions::empty());
    effect.setFrame(backdrop);

    if let Some(layer) = host.layer() {
        let rect = CGRect::new(
            &CGPoint::new(frame.origin.x, frame.origin.y),
            &CGSize::new(frame.size.width, frame.size.height),
        );
        unsafe {
            let _: () = msg_send![effect, setCornerRadius: radius + pixel];
            let existing: Option<Retained<AnyObject>> = msg_send![&*layer, mask];
            let mask: Retained<AnyObject> = match existing {
                Some(mask) if msg_send![&*mask, isKindOfClass: class!(CAShapeLayer)] => mask,
                _ => msg_send![class!(CAShapeLayer), new],
            };
            let path = CGPathCreateWithRoundedRect(rect, radius, radius, std::ptr::null());
            let _: () = msg_send![&*mask, setPath: path];
            let _: () = msg_send![&*layer, setMask: &*mask];
            core_foundation::base::CFRelease(path);
        }
    }
    unsafe { let _: () = msg_send![class!(CATransaction), commit]; }
}

// Tags assigned by the pinned window-vibrancy version. The same bounds
// updates drive the AppKit glass view and the older Popover fallback.
const LIQUID_GLASS_VIEW_TAG: isize = 96945937;

pub fn window_material_view(
    host: &tauri_nspanel::objc2_app_kit::NSView,
) -> Option<tauri_nspanel::objc2::rc::Retained<tauri_nspanel::objc2_app_kit::NSView>> {
    const VIBRANCY_VIEW_TAG: isize = 91376254;

    host.viewWithTag(LIQUID_GLASS_VIEW_TAG)
        .or_else(|| host.viewWithTag(VIBRANCY_VIEW_TAG))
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
