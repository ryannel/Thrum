use std::{num::NonZeroUsize, sync::Arc};

use crate::{
    Config, Error, Fate, Handle, Listener, Mix, MusicId, Outcome, Place, Play, PlayNumber, SoundId,
    VoiceSettings, Volumes,
    mix::{
        Command, EmitterVoice, StateChange,
        music::{MusicChange, Request, Selection},
    },
};

use super::{LAYER_NAMES, layered_fixture};

const LENGTH: usize = 16_385;
const STEPS: &[(usize, Step)] = &[
    (
        0,
        Step::Emitter(0, 0, settings(0.625, 0.9, Some(at(-1.0, 0.25))), false),
    ),
    (37, Step::Play(0, settings(0.25, 1.07, None), None)),
    (70, Step::Play(1, settings(0.375, 0.5, None), None)),
    (84, Step::Play(2, settings(1.0, 1.1, None), Some(1))),
    (85, Step::Play(2, settings(1.0, 1.0, None), Some(1))),
    (
        127,
        Step::Listener(Listener {
            position: [-0.5, 0.0, 0.0],
            right: [0.0, 1.0, 0.0],
            near: 0.25,
            air: 0.0,
        }),
    ),
    (
        174,
        Step::Emitter(0, 0, settings(0.875, 1.5, Some(at(1.75, 0.0))), false),
    ),
    (
        250,
        Step::Emitter(1, 1, settings(0.5, 0.85, Some(at(-1.5, 1.0))), false),
    ),
    (
        256,
        Step::Emitter(0, 0, settings(0.875, 1.5, Some(at(1.75, 0.0))), true),
    ),
    (
        413,
        Step::Emitter(0, 0, settings(0.875, 1.5, Some(at(1.75, 0.0))), false),
    ),
    (
        601,
        Step::Volumes(Volumes {
            master: 0.75,
            music: 0.5,
            effects: 0.75,
        }),
    ),
    (701, Step::Stop(3)),
    (911, Step::End(0)),
    (
        999,
        Step::Play(0, settings(0.5, 2.0, Some(at(0.0, 0.75))), None),
    ),
    (1200, Step::End(1)),
    (1501, Step::Play(1, settings(1.0, 0.5, None), None)),
    (2021, Step::Play(3, settings(0.5, 1.0, None), None)),
    (2250, Step::Emitter(0, 3, settings(0.5, 1.0, None), false)),
    (3000, Step::End(0)),
    (3030, Step::Music(Some(0), 256)),
    (5600, Step::Music(Some(1), 777)),
    (5989, Step::Music(Some(2), 1337)),
    (7700, Step::Music(None, 320)),
    (8193, Step::Layers(0, [1.0, 0.5, 0.0, 0.0], 128)),
    (9001, Step::Layers(0, [1.0, 0.25, 0.0, 1.0], 1500)),
    (10_999, Step::Layers(1, [1.0, 0.25, 0.0, 1.0], 48_000)),
    (12_777, Step::Layers(1, [1.0, 0.25, 0.75, 0.5], 3000)),
];

const fn at(x: f32, y: f32) -> Place {
    Place {
        position: [x, y, 0.0],
        radius: 4.0,
    }
}

const fn settings(volume: f32, pitch: f32, place: Option<Place>) -> VoiceSettings {
    VoiceSettings {
        volume,
        pitch,
        place,
        muffle: 0.0,
    }
}

#[derive(Clone, Copy)]
enum Step {
    Play(usize, VoiceSettings, Option<usize>),
    Emitter(usize, usize, VoiceSettings, bool),
    End(usize),
    Stop(u64),
    Listener(Listener),
    Volumes(Volumes),
    Music(Option<usize>, u32),
    Layers(usize, [f32; 4], u32),
}

/// The frame-addressed reference script. Set it up before pulling and use arbitrary buffer sizes.
pub struct ReferenceRun {
    mix: Mix,
    handle: Handle,
    sounds: [SoundId; 4],
    tracks: [MusicId; 3],
    layers: [Selection; 2],
    frame: usize,
    next: usize,
    number: u64,
}

impl Default for ReferenceRun {
    fn default() -> Self {
        Self::new(super::REFERENCE_PRODUCTS).expect("valid retained reference products")
    }
}

impl ReferenceRun {
    /// Prepares the frame script with a cooked sound and three cooked music tracks.
    ///
    /// # Errors
    /// Returns a format or audio setup error.
    ///
    /// # Panics
    /// The reference's fixed PCM fixtures do not fit in their sample type.
    pub fn new([effect, first, second, third]: [&[u8]; 4]) -> Result<Self, Error> {
        let config = Config {
            one_shots: 2,
            emitters: 2,
            ..Config::default()
        };
        let (mut handle, mut mix) = Handle::new(config)?;
        let mono: Arc<[i16]> = (0_i32..509)
            .map(|i| i16::try_from(i * 83 % 12_001 - 6_000).expect("bounded mono sample"))
            .collect();
        let stereo: Arc<[i16]> = (0_i32..1021)
            .flat_map(|i| {
                [
                    i16::try_from(i * 277 % 24_001 - 12_000).expect("bounded left sample"),
                    i16::try_from(i * 967 % 20_001 - 10_000).expect("bounded right sample"),
                ]
            })
            .collect();
        let full: Arc<[i16]> = (0..1901)
            .map(|i| if i % 23 < 11 { 32767 } else { -32768 })
            .collect();
        let sounds = [
            handle.add_sound(mono, 1)?,
            handle.add_sound(stereo, 2)?,
            handle.add_sound(full, 1)?,
            handle.add_cooked_sound(effect)?,
        ];
        let tracks = [
            handle.add_music(first)?,
            handle.add_music(second)?,
            handle.add_music(third)?,
        ];
        let original = handle.add_music(&layered_fixture(5241, Some(93), false, &LAYER_NAMES))?;
        let replacement = handle.add_music(&layered_fixture(5241, Some(93), true, &LAYER_NAMES))?;
        let mut layers = [original, replacement]
            .map(|id| handle.music_selection(id).expect("registered recording"));
        // The script bypasses the command queue, with both data versions prepared upfront.
        // Set them under the same logical identity as the public replacement path does.
        layers[1].id = original;
        mix.start_pulling();
        Ok(Self {
            mix,
            handle,
            sounds,
            tracks,
            layers,
            frame: 0,
            next: 0,
            number: 0,
        })
    }

    /// Remaining stereo frames.
    pub fn remaining(&self) -> usize {
        LENGTH - self.frame
    }

    /// Writes up to the requested stereo frames, returning the number written.
    pub fn pull(&mut self, output: &mut [f32]) -> usize {
        let count = self.remaining().min(output.len() / 2);
        let end = self.frame + count;
        let mut written = 0;
        while self.frame < end {
            while STEPS
                .get(self.next)
                .is_some_and(|&(at, _)| at == self.frame)
            {
                self.apply(STEPS[self.next].1);
                self.next += 1;
            }
            let until = STEPS.get(self.next).map_or(end, |&(at, _)| at.min(end));
            let frames = until - self.frame;
            self.mix
                .render(&mut output[written * 2..(written + frames) * 2]);
            written += frames;
            self.frame = until;
        }
        written
    }

    fn apply(&mut self, step: Step) {
        let command = match step {
            Step::Play(clip, settings, limit) => {
                self.number += 1;
                let sound = self.sounds[clip];
                let play = Play {
                    sound,
                    settings,
                    limit: limit.and_then(NonZeroUsize::new),
                    event: self.number,
                    tick: None,
                };
                let outcome = Outcome {
                    number: PlayNumber(self.number),
                    event: play.event,
                    tick: None,
                    epoch: 0,
                    fate: Fate::Started,
                };
                Command::Play(
                    play,
                    outcome,
                    self.handle.diagnostic_samples(sound),
                    false,
                    0,
                )
            }
            Step::Emitter(slot, clip, settings, held) => {
                let sound = self.sounds[clip];
                Command::State(
                    0,
                    StateChange::Emitter(
                        slot,
                        Some(EmitterVoice {
                            path: crate::rooms::Path::Dry,
                            identity: slot as u64 + 1,
                            sound,
                            settings,
                            held,
                            start_phase: None,
                            samples: self.handle.diagnostic_samples(sound),
                        }),
                        None,
                    ),
                )
            }
            Step::End(slot) => Command::State(0, StateChange::Emitter(slot, None, None)),
            Step::Stop(number) => Command::Stop(PlayNumber(number)),
            Step::Listener(listener) => Command::State(
                0,
                StateChange::Listener(listener, crate::DEFAULT_FORWARD, crate::SpatialMode::Stereo),
            ),
            Step::Volumes(volumes) => {
                Command::State(0, StateChange::Volumes(volumes, crate::Buses::default()))
            }
            Step::Layers(version, gains, frames) => Command::State(
                0,
                StateChange::Music(MusicChange {
                    request: Request {
                        selection: Some(self.layers[version].clone()),
                        frames,
                        gains,
                    },
                    number: self.next as u64 + 1,
                    replaces_say: None,
                }),
            ),
            Step::Music(track, frames) => Command::State(
                0,
                StateChange::Music(MusicChange {
                    request: Request {
                        selection: track
                            .and_then(|track| self.handle.music_selection(self.tracks[track])),
                        gains: [1.0; 4],
                        frames,
                    },
                    number: self.next as u64 + 1,
                    replaces_say: None,
                }),
            ),
        };
        self.mix.apply(command);
    }
}

/// FNV-1a over little-endian IEEE 754 bits in interleaved sample order.
pub struct Digest(u64);

impl Default for Digest {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Digest {
    /// Folds consecutive samples into the digest.
    pub fn write(&mut self, samples: &[f32]) {
        for sample in samples {
            for byte in sample.to_bits().to_le_bytes() {
                self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
            }
        }
    }

    /// The folded digest so far.
    pub fn finish(&self) -> u64 {
        self.0
    }
}
