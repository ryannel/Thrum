//! Keeps what a mix sounded like for a while, and how loud each of its sources was in it.

use std::collections::{BTreeMap, VecDeque};

use crate::{
    RATE,
    report::{Missed, Report, Where, within},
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
    /// The game's pause holds it.
    pub held: bool,
}

/// A source that something asked for and that made no sound.
#[derive(Clone, Debug, PartialEq)]
pub struct Soundless {
    /// What is known of it.
    pub fact: Fact,
    /// The second it was asked for, counted like the seconds of a [`Report`].
    pub at: f32,
    /// Seconds from then until now.
    pub since: f32,
}

/// One source's levels, look after look.
pub(crate) struct Track {
    pub(crate) fact: Option<Fact>,
    /// The hop it was first told of in, and the last it was asked for in. None goes on.
    begun: u64,
    until: Option<u64>,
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

    /// Whether anything but silence is in it.
    pub(crate) fn is_heard(&self) -> bool {
        !is_nothing(self.loud)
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
    /// It is what somebody hears by itself.
    alone: bool,
}

/// One sound by itself, as loud as it is in the mix, from the moment somebody asked for it.
struct Alone {
    name: String,
    frames: Vec<[f32; 2]>,
    /// What has come of the frame that is being mixed.
    now: [f32; 2],
}

/// Whether a source is the sound that is asked for by this name, or a layer of the track.
fn is_of(fact: Option<&Fact>, asked: &str) -> bool {
    fact.is_some_and(|fact| names(&fact.name, asked))
}

fn names(name: &str, asked: &str) -> bool {
    let rest = name.strip_prefix(asked);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(": "))
}

/// Keeps the last stretch of a mix, or all of it.
pub struct Recorder {
    /// Hops that are kept. None keeps them all.
    keep: Option<usize>,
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
    alone: Option<Alone>,
}

impl Recorder {
    /// Keeps the last `seconds` of a mix.
    #[must_use]
    pub fn new(seconds: u32) -> Self {
        Self {
            keep: Some((seconds as usize * RATE as usize).div_ceil(HOP) + 1),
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
            alone: None,
        }
    }

    /// Hear this sound by itself from now on, or all of the mix again. A track's name is all of its
    /// layers.
    pub fn only(&mut self, name: Option<&str>) {
        self.alone = name.map(|name| Alone {
            name: name.to_owned(),
            frames: Vec::new(),
            now: [0.0; 2],
        });
        for own in &mut self.sounding {
            let fact = self
                .tracks
                .get(&own.key)
                .and_then(|track| track.fact.as_ref());
            own.alone = name.is_some_and(|name| is_of(fact, name));
        }
    }

    /// Whether a report tells of a sound of this name now.
    #[must_use]
    pub fn tells_of(&self, name: &str) -> bool {
        let alone = self.alone.as_ref();
        alone.is_none_or(|alone| names(name, &alone.name))
    }

    fn is_alone(&self, fact: Option<&Fact>) -> bool {
        let alone = self.alone.as_ref();
        alone.is_some_and(|alone| is_of(fact, &alone.name))
    }

    /// Forget nothing from now on. A minute takes some 25 MB.
    pub const fn keep_all(&mut self) {
        self.keep = None;
    }

    /// Say what the source `key` is, or that it has moved. A loop goes on until [`Self::end`], and
    /// anything else was asked for in this moment.
    pub fn tell(&mut self, key: u64, fact: Fact) {
        let until = (fact.kind != Kind::Loop).then_some(self.hop);
        if self.alone.is_some() {
            let alone = self.is_alone(Some(&fact));
            for own in self.sounding.iter_mut().filter(|own| own.key == key) {
                own.alone = alone;
            }
        }
        let track = self.track(key);
        track.until = until;
        track.fact = Some(fact);
    }

    /// Nothing asks for the source `key` any more.
    pub fn end(&mut self, key: u64) {
        let hop = self.hop;
        if let Some(track) = self.tracks.get_mut(&key) {
            track.until = Some(hop);
        }
    }

    /// The source `key` never came to be: the mix refused it.
    pub fn refuse(&mut self, key: u64) {
        self.tracks.remove(&key);
    }

    /// Say that a sound was played now and not heard.
    pub fn miss(&mut self, missed: Missed) {
        self.missed.push_back((self.hop, missed));
    }

    fn track(&mut self, key: u64) -> &mut Track {
        let first = self.hop;
        self.tracks.entry(key).or_insert_with(|| Track {
            fact: None,
            begun: first,
            until: Some(first),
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
                let fact = self.tracks.get(&key).and_then(|track| track.fact.as_ref());
                let alone = self.is_alone(fact);
                self.sounding.push(Sounding {
                    key,
                    hops: Box::new([[[0.0; 2]; HOP]; 2]),
                    heard: [false; 2],
                    alone,
                });
            }
        }
        let own = &mut self.sounding[self.next];
        // A voice that ends can sound twice in a frame: as itself and as what fades out.
        let slot = &mut own.hops[1][self.at];
        *slot = [slot[0] + frame[0], slot[1] + frame[1]];
        own.heard[1] |= !is_nothing(frame);
        if own.alone
            && let Some(alone) = &mut self.alone
        {
            alone.now = [alone.now[0] + frame[0], alone.now[1] + frame[1]];
        }
        self.next += 1;
    }

    /// The whole mix in this frame, before its limiter.
    pub fn whole(&mut self, frame: [f32; 2]) {
        self.next = 0;
        if let Some(alone) = &mut self.alone {
            alone.frames.push(std::mem::take(&mut alone.now));
        }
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
        let Some(keep) = self.keep else { return };
        while self.frames.len() >= (keep + 1) * HOP {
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
        if self.keep.is_none_or(|keep| self.highest.len() <= keep) {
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
                || track.until.is_none_or(|until| until >= first)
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

    /// The frame kept that the last `seconds` begin at, or the first that a sound was alone in.
    fn from(&self, seconds: f64) -> usize {
        let most = self.alone.as_ref().map(|alone| alone.frames.len());
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "at most what is kept"
        )]
        let last = (seconds.max(0.0) * f64::from(RATE)).round() as usize;
        let last = last.min(most.unwrap_or(usize::MAX));
        self.frames.len().saturating_sub(last)
    }

    /// The last `seconds` of the mix, or all that is kept. Of a sound that is heard by itself, they
    /// are that sound's.
    #[must_use]
    pub fn last(&self, seconds: f64) -> Vec<[f32; 2]> {
        let from = self.from(seconds);
        match &self.alone {
            Some(alone) => {
                let count = self.frames.len() - from;
                alone.frames[alone.frames.len() - count..].to_vec()
            }
            None => self.frames.range(from..).copied().collect(),
        }
    }

    /// The sources that were asked for in the last `seconds`, or in all that is kept, and made no
    /// sound in them.
    #[must_use]
    pub fn soundless(&self, seconds: f64) -> Vec<Soundless> {
        let begins = self.first + (self.from(seconds) / HOP) as u64;
        #[expect(clippy::cast_possible_truncation, reason = "seconds of a run")]
        let second = |hop: u64| (hop as f64 * HOP as f64 / f64::from(RATE)) as f32;
        self.tracks
            .values()
            .filter(|track| track.until.is_none_or(|until| until >= begins))
            .filter(|track| !within(track, begins, self.hop).any(|(_, told)| told.is_heard()))
            .filter_map(|track| {
                let fact = track.fact.clone().filter(|fact| fact.kind != Kind::Echo)?;
                self.tells_of(&fact.name).then_some(Soundless {
                    fact,
                    at: second(track.begun),
                    since: second(self.hop - track.begun),
                })
            })
            .collect()
    }

    /// What was heard in the last `seconds`, or in all that is kept.
    #[must_use]
    pub fn report(&self, seconds: f64) -> Report {
        let from = self.from(seconds);
        let (kept, heard) = (self.seconds(), self.heard());
        #[expect(clippy::cast_possible_truncation, reason = "seconds of a run")]
        let stretch = Stretch {
            from: (heard - kept + from as f64 / f64::from(RATE)) as f32,
            left_out: (seconds.min(heard) - kept).max(0.0) as f32,
            frames: self.last(seconds),
            begins: self.first + (from / HOP) as u64,
            ends: self.hop,
            highest: &self.highest,
            highest_from: self.hop - self.highest.len() as u64,
            tracks: &self.tracks,
            missed: &self.missed,
        };
        let mut report = crate::report::of(&stretch);
        if let Some(alone) = &self.alone {
            // How it came through is told as the whole mix had it.
            report.sounds.retain(|own| names(&own.name, &alone.name));
            report.missed.retain(|own| names(&own.name, &alone.name));
            report.limited = None;
            report.left_out = 0.0;
            report.alone = Some(alone.name.clone());
        }
        report
    }
}

/// What a report is made from.
pub(crate) struct Stretch<'a> {
    /// The run's second it begins at, and the seconds before that which are no longer kept.
    pub(crate) from: f32,
    pub(crate) left_out: f32,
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
