//! Fixed stereo sums and sample-rate controls. No bus owns a playback clock.
use crate::spatial::glide;

/// Processing for a single stereo bus.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bus {
    /// Linear target in 0..=1. Uses the mix volume glide.
    pub gain: f32,
    /// Optional one-pole coefficient in (0, 1]. Disabling clears both channels.
    pub low_pass: Option<f32>,
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            gain: 1.0,
            low_pass: None,
        }
    }
}

/// Speech side chain. The default lowers music to half over 10 ms and restores it over 100 ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ducking {
    /// Minimum music multiplier in 0..=1. Set to unity to disable.
    pub floor: f32,
    /// Maximum decrease per frame in (0, 1].
    pub attack: f32,
    /// Maximum increase per frame in (0, 1].
    pub release: f32,
}

impl Default for Ducking {
    fn default() -> Self {
        Self {
            floor: 0.5,
            attack: 0.5 / 480.0,
            release: 0.5 / 4800.0,
        }
    }
}

/// Independent controls upstream of the player's three volumes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Buses {
    /// One-shots requested as speech.
    pub speech: Bus,
    /// Ordinary one-shots and emitters.
    pub effects: Bus,
    /// Combined streams after layer gains and cross-fades.
    pub music: Bus,
    /// One envelope shared by all speech.
    pub ducking: Ducking,
}

impl Buses {
    pub(crate) fn valid(self) -> bool {
        let unit = |v| (0.0..=1.0).contains(&v);
        let positive = |v| unit(v) && v > 0.0;
        [self.speech, self.effects, self.music]
            .iter()
            .all(|b| unit(b.gain) && b.low_pass.is_none_or(positive))
            && unit(self.ducking.floor)
            && positive(self.ducking.attack)
            && positive(self.ducking.release)
    }
}

#[derive(Default)]
pub(crate) struct Sums {
    pub(crate) speech: [f32; 2],
    pub(crate) effects: [f32; 2],
    pub(crate) speaking: bool,
    /// What the placed voices send to the echo, while there is one.
    pub(crate) sent: Option<f32>,
}

impl Sums {
    /// Everything but the music so far.
    pub(crate) fn heard(&self) -> [f32; 2] {
        std::array::from_fn(|side| self.effects[side] + self.speech[side])
    }
}

struct ChannelPair {
    gain: f32,
    history: [f32; 2],
}

impl ChannelPair {
    fn new(bus: Bus) -> Self {
        Self {
            gain: bus.gain,
            history: [0.0; 2],
        }
    }

    fn process(&mut self, input: [f32; 2], bus: Bus, step: f32) -> [f32; 2] {
        let scaled = input.map(|v| v * self.gain);
        self.gain = glide(self.gain, bus.gain, step);
        if let Some(a) = bus.low_pass {
            for (y, x) in self.history.iter_mut().zip(scaled) {
                *y += a * (x - *y);
            }
            self.history
        } else {
            self.history = [0.0; 2];
            scaled
        }
    }
}

pub(crate) struct Processor {
    pub(crate) target: Buses,
    speech: ChannelPair,
    effects: ChannelPair,
    music: ChannelPair,
    duck: f32,
}

impl Processor {
    pub(crate) fn new(target: Buses) -> Self {
        Self {
            target,
            speech: ChannelPair::new(target.speech),
            effects: ChannelPair::new(target.effects),
            music: ChannelPair::new(target.music),
            duck: 1.0,
        }
    }

    pub(crate) fn process(
        &mut self,
        sums: &Sums,
        music: Option<[f32; 2]>,
        step: f32,
        audible: bool,
    ) -> ([f32; 2], Option<[f32; 2]>) {
        let b = self.target;
        let active = sums.speaking && audible && self.speech.gain > 0.0;
        let d = b.ducking;
        let target = if active { d.floor } else { 1.0 };
        self.duck = glide(
            self.duck,
            target,
            if target < self.duck {
                d.attack
            } else {
                d.release
            },
        );
        let speech = self.speech.process(sums.speech, b.speech, step);
        let effects = self.effects.process(sums.effects, b.effects, step);
        let track = self.music.process(music.unwrap_or_default(), b.music, step);
        (
            std::array::from_fn(|i| effects[i] + speech[i]),
            Some(track.map(|x| x * self.duck)),
        )
    }
}
