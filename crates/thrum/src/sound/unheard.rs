//! The sounds that did not play, and why.

use std::collections::BTreeMap;

use super::SoundAsset;

/// Why a sound that was played was not heard.
///
/// ```
/// assert_eq!(thrum::Unheard::OutOfRange.to_string(), "it was out of range");
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Unheard {
    /// Its recording was not loaded yet.
    ///
    /// ```
    /// assert_eq!(thrum::Unheard::NotLoaded.name(), "not loaded yet");
    /// ```
    NotLoaded,
    /// Its own `.limit(n)` voices were sounding, or the mix had no quieter voice to give it, or
    /// too many sounds were already on their way with `.travels()`.
    ///
    /// ```
    /// assert_eq!(thrum::Unheard::TooMany.name(), "too many at once");
    /// ```
    TooMany,
    /// It was played farther from the listener than its radius.
    ///
    /// ```
    /// assert_eq!(thrum::Unheard::OutOfRange.name(), "out of range");
    /// ```
    OutOfRange,
    /// Nothing was playing the mix: there is no sound device, or a page that waits for the
    /// player's first key or click.
    ///
    /// ```
    /// assert_eq!(thrum::Unheard::NoDevice.name(), "no device");
    /// ```
    NoDevice,
    /// It was played on a [`Spot3d`](crate::Spot3d) of an entity that has no place in 3D, or that
    /// went longer ago than an event is kept.
    ///
    /// ```
    /// assert_eq!(thrum::Unheard::Nowhere.name(), "nowhere");
    /// ```
    Nowhere,
}

impl Unheard {
    /// The reason as `thrum mcp` names it.
    ///
    /// ```
    /// assert_eq!(thrum::Unheard::NoDevice.name(), "no device");
    /// ```
    pub const fn name(self) -> &'static str {
        match self {
            Self::NotLoaded => "not loaded yet",
            Self::TooMany => "too many at once",
            Self::OutOfRange => "out of range",
            Self::NoDevice => "no device",
            Self::Nowhere => "nowhere",
        }
    }
}

impl std::fmt::Display for Unheard {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        output.write_str(match self {
            Self::NotLoaded => "its recording was not loaded yet",
            Self::TooMany => "too many were sounding at once",
            Self::OutOfRange => "it was out of range",
            Self::NoDevice => "no device was playing sound",
            Self::Nowhere => "the entity it was on has no place",
        })
    }
}

/// A sound a test screen's pictures played that was not heard.
///
/// ```
/// fn far(sound: &thrum::UnheardSound) -> bool { sound.why == thrum::Unheard::OutOfRange }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct UnheardSound {
    /// The sound played.
    ///
    /// ```
    /// fn read(value: &thrum::UnheardSound) -> thrum::SoundAsset { value.sound }
    /// ```
    pub sound: SoundAsset,
    /// Why it was not heard.
    ///
    /// ```
    /// fn read(value: &thrum::UnheardSound) -> thrum::Unheard { value.why }
    /// ```
    pub why: Unheard,
}

/// How many plays were heard, and how many were not for each sound and reason.
#[derive(Default)]
pub(crate) struct Tally {
    #[cfg_attr(
        all(feature = "play", not(any(feature = "sound", feature = "dev"))),
        expect(dead_code, reason = "a sound output and the tools read the count")
    )]
    pub(crate) started: u64,
    unheard: BTreeMap<(u128, Unheard), (String, u64)>,
    no_device: bool,
    flat: bool,
}

impl Tally {
    /// Counts a sound that was not heard, and gives the line that says so the first time. A
    /// missing device is said once for all of them.
    pub(super) fn unheard(
        &mut self,
        sound: SoundAsset,
        why: Unheard,
        name: impl FnOnce() -> String,
    ) -> Option<String> {
        if let Some((_, times)) = self.unheard.get_mut(&(sound.id, why)) {
            *times += 1;
            return None;
        }
        let name = name();
        let said = why == Unheard::NoDevice && std::mem::replace(&mut self.no_device, true);
        let line = (!said).then(|| format!("sound {name} did not play: {why}"));
        self.unheard.insert((sound.id, why), (name, 1));
        line
    }

    /// The line that says, the first time, that a sound in a 3D scene has a place without depth.
    pub(super) fn flat(&mut self, name: impl FnOnce() -> String) -> Option<String> {
        (!std::mem::replace(&mut self.flat, true)).then(|| {
            format!(
                "sound {} was played at a Vec2 in a 3D scene, which is a place with z = 0. Give `at` a Vec3.",
                name()
            )
        })
    }

    /// Each sound that was not heard, with the reason and how often.
    #[cfg(feature = "dev")]
    pub(crate) fn unheard_sounds(&self) -> impl Iterator<Item = (&str, Unheard, u64)> {
        self.unheard
            .iter()
            .map(|(&(_, why), (name, times))| (name.as_str(), why, *times))
    }
}
