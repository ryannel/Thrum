//! Audio source import. Shipping packages read the resulting products through `thrum-asset`.
mod encode;
mod source;
mod stand_in;

use std::path::{Component, Path, PathBuf};

use thrum_asset::audio::{
    MAX_MUSIC_LAYERS, SAMPLE_RATE, layered_music_header, layered_music_header_size, music_header,
    qoa::FRAME_SAMPLES, sound_header,
};

use crate::CookError;
pub(crate) use stand_in::is_stand_in;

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
pub(crate) struct MusicSettings {
    loop_seconds: Option<f64>,
    #[serde(default, deserialize_with = "requested_layers")]
    layers: Option<Vec<PathBuf>>,
}

fn requested_layers<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Vec<PathBuf>>, D::Error> {
    serde::Deserialize::deserialize(deserializer).map(Some)
}

/// A game's `Music(..)` file, `<stem>.music.ron`: the SDK's spelling of a music description.
#[derive(serde::Deserialize)]
#[serde(rename = "Music", deny_unknown_fields)]
struct GameMusic {
    #[serde(default, deserialize_with = "present")]
    loop_from: Option<f64>,
    #[serde(default, deserialize_with = "requested_layers")]
    layers: Option<Vec<PathBuf>>,
}

/// A field written without `Some(..)`, as a game maker writes it.
fn present<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    serde::Deserialize::deserialize(deserializer).map(Some)
}

/// The two spellings of a music description beside its recordings.
pub(crate) const MUSIC_DESCRIPTIONS: [&str; 2] = ["music.json", "music.ron"];

pub(crate) fn is_music_description(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            MUSIC_DESCRIPTIONS
                .iter()
                .any(|suffix| name.ends_with(&format!(".{suffix}")))
        })
}

fn is_game_music(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".music.ron"))
}

impl MusicSettings {
    pub(crate) fn read(path: &Path, bytes: &[u8]) -> Result<Self, CookError> {
        if is_game_music(path) {
            let text =
                std::str::from_utf8(bytes).map_err(|error| refusal(path, &error.to_string()))?;
            // A game's track plays once unless the file says where it loops from.
            let music: GameMusic =
                ron::from_str(text).map_err(|error| refusal(path, &error.to_string()))?;
            return Ok(Self {
                loop_seconds: music.loop_from,
                layers: music.layers,
            });
        }
        serde_json::from_slice(bytes).map_err(|error| refusal(path, &error.to_string()))
    }

    pub(crate) fn kind(&self) -> AudioKind {
        AudioKind::Music {
            loop_seconds: self.loop_seconds,
        }
    }

    pub(crate) fn layer_paths(&self, path: &Path) -> Result<Option<Vec<PathBuf>>, CookError> {
        let Some(layers) = &self.layers else {
            return Ok(None);
        };
        if !(1..=MAX_MUSIC_LAYERS).contains(&layers.len()) {
            return Err(refusal(
                path,
                &format!(
                    "expected one to four layers, got {}: {layers:?}",
                    layers.len()
                ),
            ));
        }
        let parent = path.parent().unwrap_or_else(|| Path::new(""));
        let mut sources: Vec<PathBuf> = Vec::with_capacity(layers.len());
        for layer in layers {
            if !layer
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
                || !layer
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| {
                        ext.eq_ignore_ascii_case("wav") || ext.eq_ignore_ascii_case("ogg")
                    })
            {
                return Err(refusal(
                    path,
                    &format!("invalid relative WAV or Ogg layer {}", layer.display()),
                ));
            }
            if let Some(duplicate) = sources
                .iter()
                .find(|other| other.file_stem() == layer.file_stem())
            {
                return Err(refusal(
                    path,
                    &format!(
                        "duplicate layer name in {} and {}",
                        duplicate.display(),
                        layer.display()
                    ),
                ));
            }
            sources.push(parent.join(layer));
        }
        Ok(Some(sources))
    }

    pub(crate) fn cook_layers(
        &self,
        description: &Path,
        layers: &[(PathBuf, Vec<u8>)],
    ) -> Result<Vec<u8>, CookError> {
        let mut recordings = Vec::with_capacity(layers.len());
        let mut names = Vec::with_capacity(layers.len());
        let mut expected = None;
        for (path, bytes) in layers {
            let source = source::read(bytes).map_err(|reason| refusal(path, &reason))?;
            let channels = source.channels;
            let pcm = source::at_output_rate(source, self.loop_seconds)
                .map_err(|reason| refusal(path, &reason))?;
            let frames = pcm.len() / usize::from(channels);
            if let Some((first, expected_channels, expected_frames)) = expected {
                if channels != expected_channels || frames != expected_frames {
                    return Err(refusal(
                        description,
                        &format!(
                            "layer {} has {channels} channels and {frames} frames after resampling, but {} has {expected_channels} channels and {expected_frames} frames",
                            path.display(),
                            Path::display(first)
                        ),
                    ));
                }
            } else {
                expected = Some((path.as_path(), channels, frames));
            }
            names.push(
                path.file_stem()
                    .and_then(|stem| stem.to_str())
                    .ok_or_else(|| refusal(path, "layer filename is not UTF-8"))?,
            );
            recordings.push(pcm);
        }
        let (_, channels, frames) = expected.ok_or_else(|| refusal(description, "no layers"))?;
        let frames = u32::try_from(frames).map_err(|_| refusal(description, "too many frames"))?;
        let point = loop_point(description, frames, self.loop_seconds)?;
        let header = layered_music_header_size(&names)
            .ok_or_else(|| refusal(description, "invalid music layer names"))?;
        let mut out = vec![0; header];
        layered_music_header(&mut out, frames, channels, point, &names)
            .ok_or_else(|| refusal(description, "invalid music layer names"))?;
        let width = usize::from(channels);
        let mut encoders = recordings
            .iter()
            .map(|pcm| encode::Encoder::new(pcm, channels, point == Some(0)))
            .collect::<Vec<_>>();
        let stride = FRAME_SAMPLES as usize * width;
        for start in (0..frames as usize * width).step_by(stride) {
            for (encoder, pcm) in encoders.iter_mut().zip(&recordings) {
                encoder.frame(&mut out, &pcm[start..(start + stride).min(pcm.len())]);
            }
        }
        Ok(out)
    }
}

fn refusal(path: &Path, reason: &str) -> CookError {
    CookError::Source(format!("{}: {reason}", path.display()))
}

fn loop_point(path: &Path, frames: u32, seconds: Option<f64>) -> Result<Option<u32>, CookError> {
    seconds
        .map(|seconds| {
            let frame = (seconds * f64::from(SAMPLE_RATE)).round();
            if !seconds.is_finite() || seconds < 0.0 || frame >= f64::from(frames) {
                return Err(refusal(path, "loop point is outside the track"));
            }
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "validated rounded frame"
            )]
            let frame = frame as u32;
            Ok(frame)
        })
        .transpose()
}

/// Cook a WAV or Ogg Vorbis source, or a stand-in's description, into a 48 kHz sound or music product.
///
/// # Errors
/// Names the source and the reason its format, PCM data or loop point was refused.
pub fn cook_audio(path: &Path, bytes: &[u8], kind: AudioKind) -> Result<Vec<u8>, CookError> {
    let error = |reason| CookError::Source(format!("{}: {reason}", path.display()));
    let (channels, samples) = if is_stand_in(path) {
        let text = std::str::from_utf8(bytes).map_err(|why| error(why.to_string()))?;
        (1, stand_in::compute(text).map_err(error)?)
    } else {
        let source = source::read(bytes).map_err(error)?;
        let channels = source.channels;
        let again = match kind {
            AudioKind::Sound => source.goes_round().then_some(0.0),
            AudioKind::Music { loop_seconds } => loop_seconds,
        };
        (
            channels,
            source::at_output_rate(source, again).map_err(error)?,
        )
    };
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
            let loop_point = loop_point(path, frames, loop_seconds)?;
            let mut bytes = music_header(frames, channels, loop_point).to_vec();
            encode::qoa(
                &mut bytes,
                &samples,
                frames,
                channels,
                loop_point == Some(0),
            );
            Ok(bytes)
        }
    }
}
