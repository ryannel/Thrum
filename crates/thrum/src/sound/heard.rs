//! What a listener would say of the sound a test's game made.

use std::path::Path;

use thrum_hearing::{Report, Sound};

use super::{MusicAsset, SoundAsset};
use crate::{Error, Result};

/// What a player would have heard of a test's game, from [`TestGame::heard`](crate::TestGame::heard).
///
/// Printed, it says it all in a few lines: how loud, whether it clips, what was heard and what hid
/// it, and what was played and not heard.
///
/// ```
/// use thrum::prelude::*;
/// const VOICE: SoundAsset = SoundAsset::new("sounds/voice");
/// fn check(heard: &thrum::Heard) {
///     assert!(heard.clipped() == seconds(0) && heard.of(VOICE).came_through() > 0.6, "{heard}");
/// }
/// ```
pub struct Heard {
    pub(crate) frames: Vec<[f32; 2]>,
    pub(crate) report: Report,
}

impl Heard {
    /// How loud it was in all, in LUFS as ITU-R BS.1770 measures it. A finished game is around -23
    /// to -16, and silence is -70.
    ///
    /// ```
    /// fn quiet(heard: &thrum::Heard) -> bool { heard.loudness() < -40.0 }
    /// ```
    #[must_use]
    pub const fn loudness(&self) -> f32 {
        self.report.loudness
    }

    /// The highest that it went, between its samples too, in decibels of full scale: dBTP.
    ///
    /// ```
    /// fn headroom(heard: &thrum::Heard) -> f32 { -heard.peak() }
    /// ```
    #[must_use]
    pub const fn peak(&self) -> f32 {
        self.report.peak
    }

    /// For how long the mix went over the loudest that can be played, so that its limiter squashed it.
    ///
    /// ```
    /// use thrum::seconds;
    /// fn clean(heard: &thrum::Heard) -> bool { heard.clipped() == seconds(0) }
    /// ```
    #[must_use]
    pub fn clipped(&self) -> crate::Seconds {
        let limited = self.report.limited.as_ref();
        let over = limited.filter(|limited| limited.over > 0.0);
        crate::seconds(over.map_or(0.0, |limited| f64::from(limited.seconds)))
    }

    /// All that was heard of one sound.
    ///
    /// ```
    /// const STEP: thrum::SoundAsset = thrum::SoundAsset::new("sounds/step");
    /// fn steps(heard: &thrum::Heard) -> usize { heard.of(STEP).times() }
    /// ```
    #[must_use]
    pub fn of(&self, sound: SoundAsset) -> HeardSound<'_> {
        self.find(|own| crate::data::schema_id(&own.name, &[]) == sound.id)
    }

    /// All that was heard of one track, whose loudest layer speaks for it.
    ///
    /// ```
    /// const NIGHT: thrum::MusicAsset = thrum::MusicAsset::new("music/night", &["calm", "hunt"]);
    /// fn plays(heard: &thrum::Heard) -> bool { heard.of_music(NIGHT).loudness() > -40.0 }
    /// ```
    #[must_use]
    pub fn of_music(&self, track: MusicAsset) -> HeardSound<'_> {
        self.find(|own| {
            let name = own.name.split_once(": ").map_or(&*own.name, |own| own.0);
            crate::data::schema_id(name, &[]) == track.id
        })
    }

    fn find(&self, is: impl Fn(&Sound) -> bool) -> HeardSound<'_> {
        HeardSound(self.report.sounds.iter().find(|own| is(own)))
    }

    /// Write it as a WAV file, which every player opens and `thrum listen` draws with the sounds'
    /// names on it.
    ///
    /// ```no_run
    /// fn keep(heard: &thrum::Heard) -> thrum::Result { heard.save("tmp/night.wav") }
    /// ```
    ///
    /// # Errors
    /// The file could not be written.
    pub fn save(&self, path: impl AsRef<Path>) -> Result {
        let path = path.as_ref();
        let failed =
            |why: std::io::Error| Error::invalid(path.display().to_string(), why.to_string());
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(failed)?;
        }
        std::fs::write(path, self.wav()).map_err(failed)
    }

    pub(crate) fn wav(&self) -> Vec<u8> {
        thrum_hearing::wav::write(&self.frames, Some(&self.report))
    }
}

impl std::fmt::Display for Heard {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.report.fmt(out)
    }
}

impl std::fmt::Debug for Heard {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.report.fmt(out)
    }
}

/// All that was heard of one sound, from [`Heard::of`]. One that was never heard is silent.
///
/// ```
/// fn drowned(voice: &thrum::HeardSound) -> bool { voice.came_through() < 0.3 }
/// ```
#[derive(Clone, Copy, Debug)]
pub struct HeardSound<'a>(Option<&'a Sound>);

impl<'a> HeardSound<'a> {
    /// How many plays of it were heard, or how many things made it.
    ///
    /// ```
    /// fn never(sound: &thrum::HeardSound) -> bool { sound.times() == 0 }
    /// ```
    #[must_use]
    pub fn times(self) -> usize {
        self.0.map_or(0, |own| own.plays.len())
    }

    /// How loud it was in the mix: the loudest 0.4 seconds of each play, in LUFS.
    ///
    /// ```
    /// fn soft(sound: &thrum::HeardSound) -> bool { sound.loudness() < -35.0 }
    /// ```
    #[must_use]
    pub fn loudness(self) -> f32 {
        self.0.map_or(thrum_hearing::SILENCE, |own| own.loudness)
    }

    /// Where it was heard between the ears: -1 for the left alone, 0 for the middle, 1 for the right.
    ///
    /// ```
    /// fn from_the_right(sound: &thrum::HeardSound) -> bool { sound.side() > 0.2 }
    /// ```
    #[must_use]
    pub fn side(self) -> f32 {
        self.0.map_or(0.0, |own| own.side)
    }

    /// How much of it a listener made out through all that sounded with it, from 0 to 1. Over 0.7 it
    /// is clear, and under 0.15 it is drowned.
    ///
    /// ```
    /// fn clear(sound: &thrum::HeardSound) -> bool { sound.came_through() > 0.7 }
    /// ```
    #[must_use]
    pub fn came_through(self) -> f32 {
        self.0.map_or(0.0, |own| own.through)
    }

    /// How many decibels it stands over what sounded with it where the two are alike, or under it
    /// when that is less than nothing. So much louder, and half of it comes through.
    ///
    /// ```
    /// fn raise_it_by(voice: &thrum::HeardSound) -> f32 { (6.0 - voice.over()).max(0.0) }
    /// ```
    #[must_use]
    pub fn over(self) -> f32 {
        self.0.map_or(thrum_hearing::SILENCE, |own| own.over)
    }

    /// The sound that hid the most of it, by its name in the catalog, if any did.
    ///
    /// ```
    /// fn who(voice: &thrum::HeardSound) -> String { voice.hidden_by().unwrap_or("nothing").to_owned() }
    /// ```
    #[must_use]
    pub fn hidden_by(self) -> Option<&'a str> {
        self.0?.hidden_by.as_ref().map(|(name, _)| name.as_str())
    }
}
