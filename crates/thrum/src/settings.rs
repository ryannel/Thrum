use crate::{Resource, Result};

/// A shared game resource with authored defaults.
///
/// ```
/// use thrum::prelude::*;
/// #[derive(Settings)]
/// struct Feel {
///     #[slider(4.0..=14.0, default = 9.0, label = "Run speed")]
///     speed: Num,
/// }
/// assert_eq!(Feel::default().speed, 9);
/// ```
pub trait Settings: Resource + Default {
    /// Refuse a value outside its authored range.
    ///
    /// # Errors
    /// The value of a field is outside its slider range.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Settings)] struct Feel { #[slider(4.0..=14.0, default = 9.0)] speed: Num }
    /// assert!(Feel::default().validate().is_ok());
    /// ```
    fn validate(&self) -> Result;
}
