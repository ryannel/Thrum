//! A mix that is kept: what a player would have heard, for `thrum listen`, a test and the tools.
//!
//! It runs on the screen's clock and opens no device, so it is the same whether a device plays
//! beside it or not, and as fast as the game is stepped.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use thrum_audio::{Mix, SAMPLE_RATE, Source};
use thrum_hearing::{
    Fact, Kind, Missed, Recorder, Report, Soundless, Where,
    recording::{self, Join, Recording},
};

use super::{Ear, Unheard};

/// Seconds of a mix that are kept, unless somebody listens to the whole of it.
const KEPT: u32 = 120;
/// The most frames mixed at once: a game that stood still for longer goes on from where it is.
const MOST: usize = SAMPLE_RATE as usize;

/// The mix and what was heard of it.
pub(crate) struct Kept {
    mix: Box<Mix>,
    recorder: Recorder,
    /// The screen's second the mix has reached.
    reached: Option<f64>,
    /// The part of a frame that is still to be mixed.
    owed: f64,
    frames: Vec<[f32; 2]>,
    /// Plays that the mix has not answered, by their event.
    asked: BTreeMap<u64, (Source, Fact)>,
    /// Every sound that something asked for.
    known: BTreeSet<String>,
    /// The cooked sounds, for whoever asks what one is like by itself.
    cooked: HashMap<String, Box<[u8]>>,
    looked: HashMap<String, Recording>,
    /// How the end of what goes round leads on: a layer of the music as the report names it, and a
    /// sound that a thing makes for as long as it is there.
    joins: HashMap<String, Join>,
}

/// Tells the recorder what the mix says of its sources.
struct Listens<'a>(&'a mut Recorder);

impl thrum_audio::Ear for Listens<'_> {
    fn source(&mut self, source: Source, frame: [f32; 2]) {
        self.0.source(source.key(), frame);
    }

    fn whole(&mut self, frame: [f32; 2]) {
        self.0.whole(frame);
    }
}

impl Kept {
    /// Keep this mix, which pulls from now on.
    pub(super) fn new(mut mix: Mix) -> Self {
        mix.start_pulling();
        let mut recorder = Recorder::new(KEPT);
        let echo = fact(Kind::Echo, "the echo of the place".to_owned());
        recorder.tell(Source::Echo.key(), echo);
        Self {
            mix: Box::new(mix),
            recorder,
            reached: None,
            owed: 0.0,
            frames: Vec::new(),
            asked: BTreeMap::new(),
            known: BTreeSet::new(),
            cooked: HashMap::new(),
            looked: HashMap::new(),
            joins: HashMap::new(),
        }
    }

    /// Forget nothing of the mix from now on.
    pub(super) const fn keep_all(&mut self) {
        self.recorder.keep_all();
    }

    /// Hear one sound by itself from now on, or all of them again.
    #[cfg(any(feature = "dev", target_os = "macos"))]
    pub(super) fn only(&mut self, sound: Option<&str>) {
        self.recorder.only(sound);
    }

    /// The screen is at this second.
    pub(super) fn begins(&mut self, seconds: f64) {
        self.reached = Some(seconds);
    }

    /// Mix up to the screen's second.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "at most a second of frames"
    )]
    pub(super) fn run_to(&mut self, seconds: f64) {
        let since = seconds - self.reached.replace(seconds).unwrap_or(0.0);
        self.owed += since.max(0.0) * f64::from(SAMPLE_RATE);
        let count = (self.owed as usize).min(MOST);
        self.owed = (self.owed - count as f64).min(1.0);
        self.mix(count);
    }

    /// Mix this many frames more, and read them.
    pub(super) fn mix(&mut self, count: usize) -> &[[f32; 2]] {
        self.frames.resize(count, [0.0; 2]);
        let samples = self.frames.as_flattened_mut();
        self.mix
            .pull_apart(samples, &mut Listens(&mut self.recorder));
        self.recorder.output(&self.frames);
        &self.frames
    }

    /// A sound was handed to the mix, which will answer whether it is heard.
    pub(super) fn played(&mut self, source: Source, event: u64, fact: Fact) {
        self.tell(source, fact.clone());
        self.asked.insert(event, (source, fact));
    }

    /// The mix answered.
    pub(super) fn answered(&mut self, event: u64, why: Option<Unheard>) {
        if let (Some((source, fact)), Some(why)) = (self.asked.remove(&event), why) {
            self.recorder.refuse(source.key());
            self.miss(fact, why);
        }
    }

    /// Something was played that the mix never got, or did not take.
    pub(super) fn miss(&mut self, fact: Fact, why: Unheard) {
        self.know(&fact.name);
        self.recorder.miss(missed(fact, 0.0, why.to_string()));
    }

    /// Say what a loop or a layer of the music is.
    pub(super) fn tell(&mut self, source: Source, fact: Fact) {
        self.know(&fact.name);
        self.recorder.tell(source.key(), fact);
    }

    /// A loop has ended.
    pub(super) fn ended(&mut self, source: Source) {
        self.recorder.end(source.key());
    }

    fn know(&mut self, name: &str) {
        if !self.known.contains(name) {
            self.known.insert(name.to_owned());
        }
    }

    /// Keep the recording behind a sound.
    pub(super) fn cooked(&mut self, name: &str, product: &[u8]) {
        self.looked.remove(name);
        self.cooked.insert(name.to_owned(), product.into());
    }

    /// Look at how a track goes round, layer by layer.
    pub(super) fn cooked_music(&mut self, name: &str, layers: &[String], product: &[u8]) {
        for (layer, own) in layers.iter().enumerate() {
            if let Ok(Some([end, again])) = thrum_audio::music_join(product, layer) {
                let join = recording::join(&end, &again);
                self.joins.insert(layer_name(name, own), join);
            }
        }
    }

    /// What a sound's recording is like by itself.
    fn recording(&mut self, name: &str) -> Option<Recording> {
        if let Some(looked) = self.looked.get(name) {
            return Some(*looked);
        }
        let frames = thrum_audio::sound_frames(self.cooked.get(name)?).ok()?;
        let looked = recording::look(&frames);
        self.looked.insert(name.to_owned(), looked);
        self.joins
            .insert(name.to_owned(), recording::join(&frames, &frames));
        Some(looked)
    }

    /// Why something that was asked for made no sound. `crowded` says that more loops are near than
    /// sound together.
    fn why(&mut self, own: &Soundless, volumes: [f32; 3], crowded: bool) -> String {
        let Soundless { fact, since, .. } = own;
        let looked = self.recording(&fact.name);
        let bus = if fact.kind == Kind::Music { 1 } else { 2 };
        let is_loop = fact.kind == Kind::Loop;
        if looked.is_some_and(|own| own.peak < Recording::SILENT) {
            "the recording is silent".to_owned()
        } else if fact.volume <= 0.0 {
            "its volume was 0".to_owned()
        } else if fact.at.is_some_and(|at| at.is_out_of_range()) {
            Unheard::OutOfRange.to_string()
        } else if volumes[0].min(volumes[bus]) <= 0.0 {
            "the player's volume for it was 0".to_owned()
        } else if fact.held {
            "the game was paused".to_owned()
        } else if *since < 0.1 + looked.map_or(0.0, |own| own.late) {
            "it had only just begun".to_owned()
        } else if is_loop && crowded {
            Unheard::TooMany.to_string()
        } else {
            "it made no sound in this time".to_owned()
        }
    }

    /// What was heard in the last seconds, as a sound and as a report on it. `names` are the game's
    /// own sounds, and `others` what it asked for that the mix does not know of, with the reason.
    pub(super) fn heard<'a>(
        &mut self,
        seconds: f64,
        names: impl Iterator<Item = &'a str>,
        volumes: [f32; 3],
        crowded: bool,
        others: Vec<(Fact, String)>,
    ) -> (Vec<[f32; 2]>, Report) {
        let mut report = self.recorder.report(seconds);
        for own in self.recorder.soundless(seconds) {
            let why = self.why(&own, volumes, crowded);
            report.miss(missed(own.fact, own.at, why));
        }
        for (fact, why) in others {
            self.know(&fact.name);
            if !self.recorder.tells_of(&fact.name) {
                continue;
            }
            report.miss(missed(fact, report.from + report.seconds, why));
        }
        report.never = names
            .filter(|_| report.alone.is_none())
            // A track is known by its layers, `music/night: calm`.
            .filter(|name| {
                let of = |known: &String| known.split(": ").next() == Some(*name);
                !self.known.iter().any(of)
            })
            .map(str::to_owned)
            .collect();
        report.volumes = Some(volumes);
        for sound in &mut report.sounds {
            sound.recording = self.recording(&sound.name);
            if matches!(sound.kind, Kind::Loop | Kind::Music) {
                sound.join = self.joins.get(&sound.name).copied();
            }
        }
        (self.recorder.last(seconds), report)
    }
}

/// What a report calls a layer of a track: `music/night: calm`, or the track's own name when it has one layer without a name.
pub(super) fn layer_name(track: &str, layer: &str) -> String {
    if layer.is_empty() {
        track.to_owned()
    } else {
        format!("{track}: {layer}")
    }
}

/// Something that was asked for at this second and not heard.
fn missed(fact: Fact, last: f32, why: String) -> Missed {
    Missed {
        name: fact.name,
        why,
        line: fact.line,
        at: fact.at,
        last,
        times: 1,
    }
}

/// Where a place is for the listener.
pub(super) fn place(ear: Ear, place: [f32; 3], radius: f32) -> Where {
    let [x, y, z]: [f32; 3] = std::array::from_fn(|axis| place[axis] - ear.at[axis]);
    let [a, b, c] = ear.right;
    let deep = ear.air > 0.0;
    Where {
        place,
        right: x * a + y * b + z * c,
        up: y,
        // What is ahead is square to what is right and what is up.
        ahead: deep.then(|| (x * c - z * a) / a.hypot(c).max(1e-6)),
        radius: radius.is_finite().then_some(radius),
    }
}

/// A fact about a sound that nothing is known of but its name.
pub(super) fn fact(kind: Kind, name: String) -> Fact {
    Fact {
        kind,
        name,
        line: None,
        on: None,
        at: None,
        tick: None,
        volume: 1.0,
        muffle: 0.0,
        held: false,
    }
}
