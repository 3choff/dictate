// Service modules
pub mod clipboard_paste;
pub mod direct_typing;
pub mod windows_focus;
pub mod word_correction;
pub mod dictionary;
pub mod platform;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "macos")]
pub mod login_item;



#[cfg(target_os = "macos")]
pub mod composition;
pub mod text_insertion;

#[cfg(target_os = "macos")]
pub mod fn_shortcut;

pub mod credentials;

pub mod api_errors;
