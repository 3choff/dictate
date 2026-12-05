//! OS conventions used by shared editing services.
use enigo::Key;
#[cfg(not(target_os = "macos"))]
pub use enigo::Enigo as NativeInput;
#[cfg(target_os = "macos")]
pub use super::macos::MacInput as NativeInput;

pub fn primary_modifier() -> Key {
    #[cfg(target_os = "macos")]
    { Key::Meta }
    #[cfg(not(target_os = "macos"))]
    { Key::Control }
}

pub fn word_delete_modifier() -> Key {
    #[cfg(target_os = "macos")]
    { Key::Alt }
    #[cfg(not(target_os = "macos"))]
    { Key::Control }
}

pub fn ensure_accessibility() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    { super::macos::ensure_accessibility() }
    #[cfg(not(target_os = "macos"))]
    { Ok(()) }
}
