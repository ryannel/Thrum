//! Audio source import. Shipping packages read the resulting products through `thrum-asset`.
mod encode;
mod source;

use std::path::Path;

use thrum_asset::audio::{SAMPLE_RATE, music_header, sound_header};

use crate::CookError;

// Bump when the audio recipe changes which sources are accepted or what bytes they produce.
pub(crate) const ACTION_VERSION: &[u8] =
    b"audio=2 hound=3.5.1 lewton=0.10.2 ogg=0.8.0 rubato=0.16.2";

/// The cooked form to emit.
#[derive(Clone, Copy, Debug)]
pub enum AudioKind {
    /// Signed 16-bit PCM for a sound effect.
    Sound,
    /// Compressed music with an optional loop point in seconds.
    Music {
        /// Position to play again after the track finishes, rounded to the nearest frame.
        loop_seconds: Option<f64>,
    },
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct MusicSettings {
    loop_seconds: Option<f64>,
}

pub(crate) fn music_settings(path: &Path, bytes: &[u8]) -> Result<AudioKind, CookError> {
    let settings: MusicSettings = serde_json::from_slice(bytes)
        .map_err(|error| CookError::Source(format!("{}: {error}", path.display())))?;
    Ok(AudioKind::Music {
        loop_seconds: settings.loop_seconds,
    })
}

/// Cook a WAV or Ogg Vorbis source into a 48 kHz sound or music product.
///
/// # Errors
/// Names the source and the reason its format, PCM data or loop point was refused.
pub fn cook_audio(path: &Path, bytes: &[u8], kind: AudioKind) -> Result<Vec<u8>, CookError> {
    let error = |reason| CookError::Source(format!("{}: {reason}", path.display()));
    let source = source::read(bytes).map_err(error)?;
    let channels = source.channels;
    let samples = source::at_output_rate(source).map_err(error)?;
    let frames = u32::try_from(samples.len() / usize::from(channels))
        .map_err(|_| error("too many audio frames".into()))?;
    match kind {
        AudioKind::Sound => {
            let mut bytes = Vec::with_capacity(32 + samples.len() * 2);
            bytes.extend(sound_header(frames, channels));
            bytes.extend(samples.into_iter().flat_map(i16::to_le_bytes));
            Ok(bytes)
        }
        AudioKind::Music { loop_seconds } => {
            let loop_point = loop_seconds
                .map(|seconds| {
                    let frame = (seconds * f64::from(SAMPLE_RATE)).round();
                    if !seconds.is_finite() || seconds < 0.0 || frame >= f64::from(frames) {
                        return Err(error("loop point is outside the track".into()));
                    }
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "validated rounded frame"
                    )]
                    Ok(frame as u32)
                })
                .transpose()?;
            let mut bytes = music_header(frames, channels, loop_point).to_vec();
            encode::qoa(&mut bytes, &samples, frames, channels);
            Ok(bytes)
        }
    }
}
