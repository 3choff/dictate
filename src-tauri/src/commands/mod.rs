// Re-export all command modules
pub mod settings;
pub mod transcription;
pub mod text_rewrite;
pub mod text_injection;
pub mod streaming;
pub mod vad;

// Re-export commonly used commands
pub use transcription::*;
pub use text_rewrite::*;
pub use text_injection::*;
pub use streaming::*;
pub use settings::*;

pub mod live_composition;
pub use live_composition::*;

pub mod credentials;
pub use credentials::*;
pub mod backup;
pub use backup::*;

pub mod onboarding;
pub use onboarding::*;
