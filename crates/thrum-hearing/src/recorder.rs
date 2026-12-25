//! Keeps what a mix sounded like for a while, and how loud each of its sources was in it.

use std::collections::{BTreeMap, VecDeque};

use crate::{
    RATE,
    report::{Missed, Report, Where},
    spectrum::{BANDS, HOP, Heard, look},
};

/// What kind of sound a source is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// It was played once.
    Play,
    /// A thing makes it for as long as it is there.
    Loop,
    /// A layer of the music.
    Music,
    /// What the place gave back of the placed sounds.
    Echo,
}

/// What is known of a source beside its sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Fact {
    /// What kind of sound it is.
    pub kind: Kind,
    /// The sound's name in the game's catalog. A layer's has its track's before it: `music/night: calm`.
    pub name: String,
    /// The line of code that played it.
    pub line: Option<String>,
    /// The thing it is on, for a loop, or the nearest to it, for a play at a place.
    pub on: Option<String>,
    /// Where it is.
    pub at: Option<Where>,
    /// The world's tick when it was played.
    pub tick: Option<u64>,
    /// Its volume as the game said it.
    pub volume: f32,
    /// How much of it a wall takes.
    pub muffle: f32,
}

/// One source's levels, look after look.
pub(crate) struct Track {
    pub(crate) fact: Option<Fact>,
    /// The look that `looks` begins with.
    pub(crate) first: u64,
    pub(crate) looks: VecDeque<Told>,
}

/// The levels of one source in one look, small enough to keep minutes of them.
#[derive(Clone, Copy)]
pub struct Told {
    /// Half decibels over -127.5 in each band of each ear, or zero for nothing.
    bands: [[u8; BANDS]; 2],
    /// Each ear's mean square, weighted for loudness.
    pub(crate) loud: [f32; 2],
}

impl Told {
    const NOTHING: Self = Self {
        bands: [[0; BANDS]; 2],
        loud: [0.0; 2],
    };

    fn new(heard: [Heard; 2]) -> Self {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a level in half decibels fits a byte"
        )]
        let small = |power: f32| {
            let level = 10.0 * power.max(1e-20).log10();
            ((level + 127.5) * 2.0).round().clamp(0.0, 255.0) as u8
        };
        Self {
            bands: heard.map(|ear| ear.bands.map(small)),
            loud: heard.map(|ear| ear.loud),
        }
    }

    /// The mean square in each band of an ear.
    pub(crate) fn bands(&self, ear: usize) -> [f32; BANDS] {
        self.bands[ear].map(|small| {
            if small == 0 {
                0.0
            } else {
                10_f32.powf((f32::from(small) / 2.0 - 127.5) / 10.0)
            }
        })
    }
}

/// A source that is sounding: its last two hops of samples.
struct Sounding {
    key: u64,
    hops: Box<[[[f32; 2]; HOP]; 2]>,
    /// Whether anything but silence is in the two.
    heard: [bool; 2],
}

/// Keeps the last stretch of a mix.
pub struct Recorder {
    /// Hops that are kept.
    keep: usize,
    frames: VecDeque<[f32; 2]>,
    /// How high the mix went in each hop before it was limited.
    highest: VecDeque<f32>,
    highest_now: f32,
    /// The hop that `frames` begins with, the hop that is being heard and how far it has come.
    first: u64,
    hop: u64,
    at: usize,
    sounding: Vec<Sounding>,
    /// Where the next source is looked for: they come in the same order every frame.
    next: usize,
    tracks: BTreeMap<u64, Track>,
    missed: VecDeque<(u64, Missed)>,
}

impl Recorder {
    /// Keeps the last `seconds` of a mix.
    #[must_use]
    pub fn new(seconds: u32) -> Self {
        Self {
            keep: (seconds as usize * RATE as usize).div_ceil(HOP) + 1,
            frames: VecDeque::new(),
            highest: VecDeque::new(),
            highest_now: 0.0,
            first: 0,
            hop: 0,
            at: 0,
            sounding: Vec::new(),
            next: 0,
            tracks: BTreeMap::new(),
            missed: VecDeque::new(),
        }
    }

    /// Say what the source `key` is, or that it has moved.
    pub fn tell(&mut self, key: u64, fact: Fact) {
        self.track(key).fact = Some(fact);
    }

    /// Say that a sound was played now and not heard.
    pub fn miss(&mut self, missed: Missed) {
        self.missed.push_back((self.hop, missed));
    }

    fn track(&mut self, key: u64) -> &mut Track {
        let first = self.hop;
        self.tracks.entry(key).or_insert_with(|| Track {
            fact: None,
            first,
            looks: VecDeque::new(),
        })
    }

    /// One source's part of the frame that [`Self::whole`] ends.
    pub fn source(&mut self, key: u64, frame: [f32; 2]) {
        if self
            .sounding
            .get(self.next)
            .is_none_or(|own| own.key != key)
        {
            if let Some(found) = self.sounding.iter().position(|own| own.key == key) {
                self.next = found;
            } else {
                if is_nothing(frame) {
                    return;
                }
                self.next = self.sounding.len();
                self.sounding.push(Sounding {
                    key,
                    hops: Box::new([[[0.0; 2]; HOP]; 2]),
                    heard: [false; 2],
                });
            }
        }
        let own = &mut self.sounding[self.next];
        // A voice that ends can sound twice in a frame: as itself and as what fades out.
        let slot = &mut own.hops[1][self.at];
        *slot = [slot[0] + frame[0], slot[1] + frame[1]];
        own.heard[1] |= !is_nothing(frame);
        self.next += 1;
    }

    /// The whole mix in this frame, before its limiter.
    pub fn whole(&mut self, frame: [f32; 2]) {
        self.next = 0;
        let high = frame[0].abs().max(frame[1].abs());
        self.highest_now = self.highest_now.max(high);
        self.at += 1;
        if self.at == HOP {
            self.at = 0;
            self.look();
        }
    }

    /// The frames of the mix as they are heard. Give them after their sources.
    pub fn output(&mut self, frames: &[[f32; 2]]) {
        self.frames.extend(frames);
        let most = self.keep * HOP;
        while self.frames.len() >= most + HOP {
            self.frames.drain(..HOP);
            self.first += 1;
        }
    }

    /// End a hop: look at every source that sounded in it.
    fn look(&mut self) {
        let hop = self.hop;
        let mut sounding = std::mem::take(&mut self.sounding);
        sounding.retain_mut(|own| {
            if own.heard == [false; 2] {
                return false;
            }
            let [first, second] = &mut *own.hops;
            let told = Told::new(look(first, second));
            let track = self.track(own.key);
            if track.looks.is_empty() {
                track.first = hop;
            }
            let gap = usize::try_from(hop - track.first).unwrap_or(usize::MAX);
            if track.looks.len() < gap {
                track.looks.resize(gap, Told::NOTHING);
            }
            track.looks.push_back(told);
            std::mem::swap(first, second);
            second.fill([0.0; 2]);
            own.heard = [own.heard[1], false];
            true
        });
        self.sounding = sounding;
        self.highest
            .push_back(std::mem::take(&mut self.highest_now));
        self.hop += 1;
        self.forget();
    }

    /// Let go of what is older than the stretch that is kept.
    fn forget(&mut self) {
        if self.highest.len() <= self.keep {
            return;
        }
        self.highest.pop_front();
        let first = self.hop - self.highest.len() as u64;
        // The tracks are gone through about twice a second.
        if !self.hop.is_multiple_of(50) {
            return;
        }
        while self.missed.front().is_some_and(|&(hop, _)| hop < first) {
            self.missed.pop_front();
        }
        let sounding = &self.sounding;
        self.tracks.retain(|key, track| {
            while track.first < first && track.looks.pop_front().is_some() {
                track.first += 1;
            }
            !track.looks.is_empty()
                || track.first >= first
                || sounding.iter().any(|own| own.key == *key)
        });
    }

    /// Seconds that are kept now.
    #[must_use]
    pub fn seconds(&self) -> f64 {
        self.frames.len() as f64 / f64::from(RATE)
    }

    /// Seconds heard in all, kept or not.
    #[must_use]
    pub fn heard(&self) -> f64 {
        self.first as f64 * HOP as f64 / f64::from(RATE) + self.seconds()
    }

    /// The frame kept that the last `seconds` begin at.
    fn from(&self, seconds: f64) -> usize {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "at most what is kept"
        )]
        let last = (seconds.max(0.0) * f64::from(RATE)).round() as usize;
        self.frames.len().saturating_sub(last)
    }

    /// The last `seconds` of the mix, or all that is kept.
    #[must_use]
    pub fn last(&self, seconds: f64) -> Vec<[f32; 2]> {
        self.frames.range(self.from(seconds)..).copied().collect()
    }

    /// What was heard in the last `seconds`, or in all that is kept.
    #[must_use]
    pub fn report(&self, seconds: f64) -> Report {
        let from = self.from(seconds);
        let stretch = Stretch {
            frames: self.frames.range(from..).copied().collect(),
            begins: self.first + (from / HOP) as u64,
            ends: self.hop,
            highest: &self.highest,
            highest_from: self.hop - self.highest.len() as u64,
            tracks: &self.tracks,
            missed: &self.missed,
        };
        crate::report::of(&stretch)
    }
}

/// What a report is made from.
pub(crate) struct Stretch<'a> {
    pub(crate) frames: Vec<[f32; 2]>,
    /// The looks it covers.
    pub(crate) begins: u64,
    pub(crate) ends: u64,
    pub(crate) highest: &'a VecDeque<f32>,
    pub(crate) highest_from: u64,
    pub(crate) tracks: &'a BTreeMap<u64, Track>,
    pub(crate) missed: &'a VecDeque<(u64, Missed)>,
}

/// Whether a frame is exactly silent, as a voice is before and after it sounds.
pub(crate) fn is_nothing(frame: [f32; 2]) -> bool {
    frame.iter().all(|own| own.abs() <= 0.0)
}
