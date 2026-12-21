use std::fmt;

/// Failure while configuring a playtest runner or speaking the worker protocol.
#[derive(Debug)]
pub enum PlaytestError {
    /// A configuration parameter was invalid before any worker ran.
    InvalidConfig(&'static str),
    /// Spawning or communicating with a worker process failed with an I/O error.
    Io(std::io::Error),
    /// Serializing a scenario or decoding a worker message failed.
    Codec(serde_json::Error),
}

impl fmt::Display for PlaytestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(message) => write!(f, "invalid playtest configuration: {message}"),
            Self::Io(error) => write!(f, "playtest worker I/O failed: {error}"),
            Self::Codec(error) => write!(f, "playtest protocol encoding failed: {error}"),
        }
    }
}

impl std::error::Error for PlaytestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::InvalidConfig(_) => None,
            Self::Io(error) => Some(error),
            Self::Codec(error) => Some(error),
        }
    }
}

impl From<std::io::Error> for PlaytestError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for PlaytestError {
    fn from(error: serde_json::Error) -> Self {
        Self::Codec(error)
    }
}
