//! Sound output lifecycle and the native Apple output.

use std::{error::Error, fmt};

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod apple;
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub use apple::{AppleOutput, OutputFormat, OutputInfo, OutputMode, Pull, Tap};

/// Service state of a sound output.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputState {
    /// No working device is connected.
    WithoutDevice,
    /// A device is open and pulling.
    Running,
    /// The owner or the system has paused pulling.
    Suspended,
}

/// Failure at the native output boundary.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OutputError {
    /// The output component or route is unavailable.
    Unavailable,
    /// The unit did not accept the mix's client format.
    ClientFormat,
    /// The unit rejected an operation with an OSStatus code.
    Unit {
        /// Operation that failed.
        operation: &'static str,
        /// Native OSStatus.
        status: i32,
    },
    /// The iOS audio session rejected configuration or activation.
    Session(i64),
    /// This diagnostic operation requires a silenced output.
    NotSilenced,
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => f.write_str("Apple audio output is unavailable"),
            Self::ClientFormat => f.write_str("audio unit did not accept 48 kHz stereo float"),
            Self::Unit { operation, status } => write!(f, "{operation} returned {status}"),
            Self::Session(code) => write!(f, "audio session returned {code}"),
            Self::NotSilenced => f.write_str("operation requires a silenced output"),
        }
    }
}

impl Error for OutputError {}

/// Couple start success to the output epoch. A failed open never starts pulling.
#[doc(hidden)]
pub fn start_output(
    mix: &mut crate::Mix,
    start: impl FnOnce() -> Result<(), OutputError>,
) -> Result<(), OutputError> {
    start()?;
    mix.start_pulling();
    Ok(())
}

/// Close the running epoch, whether the device stopped or was lost.
#[doc(hidden)]
pub fn stop_output(mix: &mut crate::Mix) {
    mix.stop_pulling();
}
