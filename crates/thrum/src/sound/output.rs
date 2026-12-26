//! The mix behind a screen: AUDIO's handle on a buffer, an Apple output, or Chrome's adapter.
//!
//! The speaker says what one picture should be heard. This turns it into AUDIO's calls and says
//! only what changed, so a layer whose volume is said again each frame keeps the move it is making.

use std::collections::{BTreeMap, HashMap};

use thrum_hearing::{Fact, Kind, Report};

use super::{Ear, EntityVoice, Line, PlayedSound, Said, Unheard, acoustics::Echo};
use crate::{Entity, data::schema_id};
use kept::Kept;

/// The most loops that sound together in a scene without depth, and in a 3D one, where a level
/// holds more of them and each is heard from less far.
const LOOPS: [usize; 2] = [16, 48];

/// How long a loop or the music may wait for its recording before the screen says so, in seconds.
const PATIENCE: f64 = 2.0;

/// The play with this event started, or was not heard and why.
pub(crate) type Answer = (u64, Option<Unheard>);

/// A voice's volume, pitch and place, and how much of it something solid takes.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Voice {
    pub(crate) volume: f32,
    pub(crate) pitch: f32,
    pub(crate) place: Option<([f32; 3], f32)>,
    pub(crate) muffle: f32,
}

/// What a mix reports, for tests and proofs.
///
/// ```
/// fn quiet(heard: &thrum::__Heard) -> bool { heard.voices == 0 }
/// ```
#[derive(Clone, Debug, Default)]
#[doc(hidden)]
#[non_exhaustive]
pub struct Heard {
    /// Interleaved left and right samples pulled by [`TestScreen::__listen`](crate::TestScreen::__listen).
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> Vec<[f32; 2]> { value.samples.clone() }
    /// ```
    pub samples: Vec<[f32; 2]>,
    /// Plays whose first frame was mixed, since the mix was made.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> u64 { value.started }
    /// ```
    pub started: u64,
    /// Plays dropped because their sound's `.limit(n)` voices were sounding.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> u64 { value.limited }
    /// ```
    pub limited: u64,
    /// Voices sounding now, including releases.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> usize { value.voices }
    /// ```
    pub voices: usize,
    /// Most voices sounding together in one frame, since the mix was made.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> usize { value.peak_voices }
    /// ```
    pub peak_voices: usize,
    /// Emitters that hold a voice.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> usize { value.voiced_emitters }
    /// ```
    pub voiced_emitters: usize,
    /// The current track's layer names, as the mix read them from the cooked track.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> Vec<String> { value.layers.clone() }
    /// ```
    pub layers: Vec<String>,
    /// The next frame of the current track, with its loop applied.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> Option<u32> { value.music_position }
    /// ```
    pub music_position: Option<u32>,
    /// Frames mixed while pulling.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> u64 { value.frames }
    /// ```
    pub frames: u64,
    /// Frames at or above the clip knee.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> u64 { value.clipped_frames }
    /// ```
    pub clipped_frames: u64,
    /// The master, music and effects volumes the mix was last given.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> [f32; 3] { value.volumes }
    /// ```
    pub volumes: [f32; 3],
    /// Loops near enough to be heard, whether or not each has a voice.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> usize { value.loops_in_range }
    /// ```
    pub loops_in_range: usize,
    /// Whether a device is playing the mix, or a test is ready to pull it.
    ///
    /// ```
    /// fn read(value: &thrum::__Heard) -> bool { value.playing }
    /// ```
    pub playing: bool,
}

/// A cooked sound or track handed to the mix, by its catalog name.
pub(crate) struct Product {
    pub(crate) name: String,
    pub(crate) music: bool,
    pub(crate) bytes: Box<[u8]>,
}

/// Native screens move between threads; Chrome's adapter holds JavaScript values that cannot.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) trait Shared: Send {}
#[cfg(not(target_arch = "wasm32"))]
impl<T: Send> Shared for T {}
#[cfg(target_arch = "wasm32")]
pub(crate) trait Shared {}
#[cfg(target_arch = "wasm32")]
impl<T> Shared for T {}

/// Where cooked products come from: given by a test, read from a store or fetched in Chrome.
pub(crate) trait Products: Shared {
    /// Products that are new or changed since the last call. Never waits.
    fn poll(&mut self) -> Vec<Product>;
    /// Read these names from now on; `true` marks a track. What was given already is not given
    /// again unless it changed.
    fn watch(&mut self, _names: Vec<(String, bool)>) {}
}

/// Products a test gives, all at once.
pub(crate) struct Given(pub(crate) Vec<Product>);

impl Given {
    /// Cooked products by catalog name. One whose name ends in `.music` is a track.
    pub(crate) fn named(products: Vec<(String, Vec<u8>)>) -> Self {
        let product = |(name, bytes): (String, Vec<u8>)| {
            let track = name.strip_suffix(".music").map(str::to_owned);
            Product {
                music: track.is_some(),
                name: track.unwrap_or(name),
                bytes: bytes.into(),
            }
        };
        Self(products.into_iter().map(product).collect())
    }
}

impl Products for Given {
    fn poll(&mut self) -> Vec<Product> {
        std::mem::take(&mut self.0)
    }
}

/// AUDIO's calls, as each target makes them.
pub(crate) trait Backend: Shared {
    fn add_sound(&mut self, product: &[u8]) -> Result<usize, String>;
    fn replace_sound(&mut self, sound: usize, product: &[u8]) -> Result<(), String>;
    fn add_music(&mut self, product: &[u8]) -> Result<usize, String>;
    fn replace_music(&mut self, track: usize, product: &[u8]) -> Result<(), String>;
    fn play(&mut self, sound: usize, voice: Voice, limit: Option<u16>, event: u64);
    fn start_emitter(&mut self, sound: usize, voice: Voice) -> Option<usize>;
    fn set_emitter(&mut self, emitter: usize, voice: Voice);
    fn hold_emitter(&mut self, emitter: usize, held: bool);
    fn end_emitter(&mut self, emitter: usize);
    fn loop_limit(&mut self, limit: usize);
    fn listener(&mut self, ear: Ear);
    /// What the place gives back of the placed sounds in it.
    fn echo(&mut self, echo: Option<Echo>);
    fn music(&mut self, track: Option<usize>, gains: &[f32], fade: f32) -> Result<(), String>;
    fn volumes(&mut self, volumes: [f32; 3]);
    fn update(&mut self);
    /// The screen's clock has come to this second. Only a mix that no device plays needs to know.
    fn run_to(&mut self, _seconds: f64) {}
    /// Whether the mix goes to nobody on purpose.
    #[cfg(feature = "dev")]
    fn is_unheard(&self) -> bool {
        false
    }
    /// What became of plays since the last call.
    fn answers(&mut self) -> Vec<Answer>;
    fn heard(&mut self) -> Heard;
    /// Loops that would be heard at the last update if each had a voice, and those with one.
    fn loops(&mut self) -> (usize, usize);
    /// Whether a proof reads the mix's record from outside the process.
    fn wants_record(&self) -> bool {
        false
    }
    /// The mix that is kept for whoever asks what was heard, if this one is.
    fn kept(&mut self) -> Option<&mut Kept> {
        None
    }
    /// Say what the last play is, in a mix that is kept.
    fn tell_play(&mut self, _event: u64, _fact: Fact) {}
    /// Say what an emitter is, in a mix that is kept.
    fn tell_emitter(&mut self, _emitter: usize, _fact: Fact) {}
    /// Say what a layer of a track is, in a mix that is kept.
    fn tell_layer(&mut self, _track: usize, _layer: usize, _fact: Fact) {}
    /// The mix's record as JSON, for a proof outside the process.
    fn set_record(&mut self, _record: String) {}
    /// Pull frames from a mix with no device.
    fn pull(&mut self, _frames: usize) -> Option<Vec<[f32; 2]>> {
        None
    }
}

struct Track {
    id: usize,
    layers: Vec<String>,
}

/// One screen's connection to its mix.
pub(crate) struct Output {
    backend: Box<dyn Backend>,
    products: Box<dyn Products>,
    /// Each catalog track's layer names, as the game was built with them.
    catalog: HashMap<u128, Vec<String>>,
    sounds: HashMap<u128, usize>,
    tracks: HashMap<u128, Track>,
    names: HashMap<u128, String>,
    emitters: BTreeMap<Entity, (Option<usize>, EntityVoice)>,
    said_music: Option<(u128, Vec<f32>)>,
    ear: Option<Ear>,
    echo: Option<Echo>,
    volumes: Option<[f32; 3]>,
    waiting: Vec<Product>,
    /// Tracks saved with other layers than the running game was built with, for the rebuilt one.
    refused: HashMap<u128, Product>,
    answers: Vec<Answer>,
    /// Loops and music whose recording is not loaded, with the second they were first wanted in.
    unloaded: HashMap<u128, f64>,
    /// The world's tick in the last picture.
    tick: u64,
    /// Lines for the screen to say, each given once.
    pub(crate) notices: Vec<String>,
    /// The most loops that sound together in this scene.
    loop_limit: usize,
    crowded: bool,
    pub(crate) findings: Vec<String>,
    timing: Timing,
}

#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
/// This process, so a proof can tell a rebuilt game's record from the old one's; a page has none.
fn process() -> u32 {
    #[cfg(target_arch = "wasm32")]
    return 0;
    #[cfg(not(target_arch = "wasm32"))]
    std::process::id()
}

/// How long the game's thread spent between pictures and receiving products, for a proof's tripwire.
#[cfg(all(feature = "play", target_arch = "wasm32"))]
use web_time::Instant;

#[derive(Default)]
struct Timing {
    #[cfg(any(feature = "play", not(target_arch = "wasm32")))]
    last: Option<Instant>,
    /// The gaps between the last pictures, in milliseconds, each marked when it borders a picture
    /// that received products, so a proof can judge a load against the gaps around it.
    gaps: std::collections::VecDeque<(f32, bool)>,
    /// The longest time one picture spent receiving products, in milliseconds.
    longest_receive: f32,
    /// The last pictures that received products: their number, the gaps before and after them and
    /// the time spent receiving, in milliseconds.
    loads: std::collections::VecDeque<Load>,
    /// How many pictures have received products.
    loaded: u64,
}

#[derive(Clone, Copy)]
#[cfg_attr(
    all(target_arch = "wasm32", not(feature = "play")),
    expect(dead_code, reason = "a page without play makes no pictures")
)]
struct Load {
    number: u64,
    before: f32,
    after: Option<f32>,
    receive: f32,
}

impl Timing {
    const KEPT: usize = 300;
    const KEPT_LOADS: usize = 16;

    fn longest_gap(&self) -> f32 {
        self.gaps.iter().map(|&(gap, _)| gap).fold(0.0, f32::max)
    }

    /// The longest gap that borders no load: what this machine does without sound loading.
    fn quiet_longest_gap(&self) -> f32 {
        self.gaps
            .iter()
            .filter(|&&(_, load)| !load)
            .map(|&(gap, _)| gap)
            .fold(0.0, f32::max)
    }

    #[cfg(any(feature = "play", not(target_arch = "wasm32")))]
    fn picture(&mut self, start: Instant, received: f32, loaded: bool) {
        self.longest_receive = self.longest_receive.max(received);
        let gap = self
            .last
            .replace(start)
            .map(|last| (start - last).as_secs_f32() * 1000.0);
        // The gap after the last load's picture is this one.
        let after_load = self.loads.back().is_some_and(|load| load.after.is_none());
        if let Some(gap) = gap {
            if self.gaps.len() == Self::KEPT {
                self.gaps.pop_front();
            }
            self.gaps.push_back((gap, loaded || after_load));
            if after_load && let Some(load) = self.loads.back_mut() {
                load.after = Some(gap);
            }
        }
        if loaded {
            self.loaded += 1;
            if self.loads.len() == Self::KEPT_LOADS {
                self.loads.pop_front();
            }
            self.loads.push_back(Load {
                number: self.loaded,
                before: gap.unwrap_or(0.0),
                after: None,
                receive: received,
            });
        }
    }

    /// The loads as `[[number, gap before, gap after or -1, receive], ...]`.
    fn loads(&self) -> String {
        let entries: Vec<String> = self
            .loads
            .iter()
            .map(|load| {
                format!(
                    "[{},{},{},{}]",
                    load.number,
                    load.before,
                    load.after.unwrap_or(-1.0),
                    load.receive
                )
            })
            .collect();
        format!("[{}]", entries.join(","))
    }
}

impl Output {
    pub(crate) fn new(
        backend: Box<dyn Backend>,
        products: Box<dyn Products>,
        sounds: &[String],
        tracks: &[(String, Vec<String>)],
        deep: bool,
    ) -> Self {
        let mut output = Self {
            backend,
            products,
            catalog: HashMap::new(),
            sounds: HashMap::new(),
            tracks: HashMap::new(),
            names: HashMap::new(),
            emitters: BTreeMap::new(),
            said_music: None,
            ear: None,
            echo: None,
            volumes: None,
            waiting: Vec::new(),
            refused: HashMap::new(),
            answers: Vec::new(),
            unloaded: HashMap::new(),
            tick: 0,
            notices: Vec::new(),
            loop_limit: 0,
            crowded: false,
            findings: Vec::new(),
            timing: Timing::default(),
        };
        output.catalogue(sounds, tracks, deep);
        output
    }

    /// Take the sounds and tracks of the game this mix now plays for. What sounds goes on: only a
    /// track whose layers the game lists otherwise starts over, from the recording saved last.
    pub(crate) fn catalogue(
        &mut self,
        sounds: &[String],
        tracks: &[(String, Vec<String>)],
        deep: bool,
    ) {
        for name in sounds.iter().chain(tracks.iter().map(|(name, _)| name)) {
            self.names.insert(schema_id(name, &[]), name.clone());
        }
        self.catalog = tracks
            .iter()
            .map(|(name, layers)| (schema_id(name, &[]), layers.clone()))
            .collect();
        self.products.watch(watched(sounds, tracks));
        self.loop_limit = LOOPS[usize::from(deep)];
        self.backend.loop_limit(self.loop_limit);
        let catalog = &self.catalog;
        let said = &mut self.said_music;
        self.tracks.retain(|id, track| {
            let agrees = catalog
                .get(id)
                .is_none_or(|layers| layers_agree(layers, &track.layers));
            if !agrees && said.as_ref().is_some_and(|(playing, _)| playing == id) {
                *said = None;
            }
            agrees
        });
        self.waiting
            .extend(self.refused.drain().map(|(_, product)| product));
    }

    /// A sound's or track's catalog name.
    pub(crate) fn name(&self, id: u128) -> Option<&str> {
        self.names.get(&id).map(String::as_str)
    }

    /// What became of plays since the last call.
    pub(crate) fn answers(&mut self) -> Vec<Answer> {
        let mut answers = std::mem::take(&mut self.answers);
        answers.extend(self.backend.answers());
        answers
    }

    fn note(&mut self, finding: String) {
        if !self.findings.contains(&finding) {
            crate::notice::say(&finding);
            self.findings.push(finding);
        }
    }

    /// Products a test hands over as if they had been saved.
    pub(crate) fn give(&mut self, products: Vec<Product>) {
        self.waiting.extend(products);
    }

    /// Hands saved products to AUDIO, and says whether there were any.
    fn receive(&mut self) -> bool {
        let mut products = std::mem::take(&mut self.waiting);
        products.extend(self.products.poll());
        let loaded = !products.is_empty();
        for product in products {
            let id = schema_id(&product.name, &[]);
            self.names.insert(id, product.name.clone());
            // This save takes the place of one that was refused.
            self.refused.remove(&id);
            if product.music {
                if let Some(track) = self.tracks.get(&id) {
                    // AUDIO refuses data whose layer names differ, and the old track plays on.
                    if let Err(error) = self.backend.replace_music(track.id, &product.bytes) {
                        self.note(format!(
                            "T0615: music {:?} was saved with other layers ({error}); the old track plays until the rebuilt game starts",
                            product.name
                        ));
                        self.refused.insert(id, product);
                    } else if let Some(kept) = self.backend.kept() {
                        kept.cooked_music(&product.name, &track.layers, &product.bytes);
                    }
                    continue;
                }
                let added = thrum_audio::music_layer_names(&product.bytes)
                    .map_err(|error| error.to_string())
                    .and_then(|layers| {
                        // A mix has few places for tracks and never gives one back, so a track
                        // the game cannot use is not added.
                        if let Some(expected) = self.catalog.get(&id)
                            && !layers_agree(expected, &layers)
                        {
                            return Ok(Err(refusal(&product.name, expected, &layers)));
                        }
                        let track = self.backend.add_music(&product.bytes)?;
                        Ok(Ok(Track { id: track, layers }))
                    });
                match added {
                    Ok(Ok(track)) => {
                        if let Some(kept) = self.backend.kept() {
                            kept.cooked_music(&product.name, &track.layers, &product.bytes);
                        }
                        self.tracks.insert(id, track);
                    }
                    Ok(Err(refusal)) => {
                        self.note(refusal);
                        self.refused.insert(id, product);
                    }
                    Err(error) => self.note(format!("music {:?}: {error}", product.name)),
                }
                continue;
            }
            if let Some(kept) = self.backend.kept() {
                kept.cooked(&product.name, &product.bytes);
            }
            if let Some(&sound) = self.sounds.get(&id) {
                if let Err(error) = self.backend.replace_sound(sound, &product.bytes) {
                    self.note(format!("sound {:?}: {error}", product.name));
                }
            } else {
                match self.backend.add_sound(&product.bytes) {
                    Ok(sound) => {
                        self.sounds.insert(id, sound);
                    }
                    Err(error) => self.note(format!("sound {:?}: {error}", product.name)),
                }
            }
        }
        loaded
    }

    pub(crate) fn picture(&mut self, said: &Said<'_>) {
        #[cfg(any(feature = "play", not(target_arch = "wasm32")))]
        let start = Instant::now();
        let loaded = self.receive();
        #[cfg(any(feature = "play", not(target_arch = "wasm32")))]
        self.timing
            .picture(start, start.elapsed().as_secs_f32() * 1000.0, loaded);
        #[cfg(not(any(feature = "play", not(target_arch = "wasm32"))))]
        let _ = loaded;
        // The listener goes first: the mix judges each play by the one it has when the play comes.
        // Only a change is said: AUDIO smooths each one, and the same value again is no work.
        if self
            .volumes
            .is_none_or(|before| bits(&before) != bits(&said.volumes))
        {
            self.backend.volumes(said.volumes);
        }
        // A camera that is nowhere leaves the listener where it was.
        if said.ear.is_finite() && self.ear.is_none_or(|before| !before.same_bits(said.ear)) {
            self.backend.listener(said.ear);
            self.ear = Some(said.ear);
        }
        if self.echo != said.echo {
            self.echo = said.echo;
            self.backend.echo(said.echo);
        }
        self.volumes = Some(said.volumes);
        self.tick = said.tick;
        for (event, play, line) in said.plays {
            let Some(&sound) = self.sounds.get(&play.sound.id) else {
                self.miss(play, line, Unheard::NotLoaded);
                self.answers.push((*event, Some(Unheard::NotLoaded)));
                continue;
            };
            let voice = Voice {
                volume: play.volume,
                pitch: play.pitch,
                place: play.place().map(|at| (at, play.radius)),
                muffle: play.muffle,
            };
            self.backend.play(sound, voice, play.limit, *event);
            if self.keeps() {
                let fact = self.played(play, line);
                self.backend.tell_play(*event, fact);
            }
        }
        self.entities(said.entities);
        self.music(said.music);
        self.report_unloaded(said);
        self.backend.update();
        self.backend.run_to(said.seconds);
        self.report_crowd();
        if self.backend.wants_record() {
            let record = self.record();
            self.backend.set_record(record);
        }
    }

    /// What there is to know of a play.
    fn played(&self, play: &PlayedSound, line: &Line) -> Fact {
        let name = self.name(play.sound.id).map(str::to_owned);
        Fact {
            line: Some(line.to_string()),
            on: line.by.map(|entity| entity.0.to_string()),
            at: play
                .place()
                .zip(self.ear)
                .map(|(at, ear)| kept::place(ear, at, play.radius)),
            tick: Some(self.tick),
            volume: play.volume,
            muffle: play.muffle,
            ..kept::fact(
                Kind::Play,
                name.unwrap_or_else(|| format!("{:?}", play.sound)),
            )
        }
    }

    /// Keep that something was played and not heard.
    pub(super) fn miss(&mut self, play: &PlayedSound, line: &Line, why: Unheard) {
        if self.backend.kept().is_none() {
            return;
        }
        let fact = self.played(play, line);
        if let Some(kept) = self.backend.kept() {
            kept.miss(fact, why);
        }
    }

    /// The name to tell a sound or a track by.
    fn called(&self, id: u128) -> String {
        let name = self.names.get(&id);
        name.map_or_else(|| format!("{id:032x}"), Clone::clone)
    }

    /// Keep all of the mix from now on, for whoever listens to a whole run.
    pub(crate) fn keep_all(&mut self) {
        if let Some(kept) = self.backend.kept() {
            kept.keep_all();
        }
    }

    /// Hear one sound by itself from now on, or all of them again.
    #[cfg(any(feature = "dev", target_os = "macos"))]
    pub(crate) fn only(&mut self, sound: Option<&str>) -> Result<(), String> {
        if let Some(sound) = sound {
            let track = sound.split(": ").next().unwrap_or(sound);
            if !self.names.values().any(|name| name == track) {
                let mut names: Vec<&str> = self.names.values().map(String::as_str).collect();
                names.sort_unstable();
                let has = names.join(", ");
                return Err(format!(
                    "the game has no sound or track {sound}. It has {has}"
                ));
            }
        }
        if let Some(kept) = self.backend.kept() {
            kept.only(sound);
        }
        Ok(())
    }

    /// What a player would have heard in the last seconds, if it is kept: the sound, and what there
    /// is to say of it. `coming` are plays that are still on their way to the listener.
    pub(super) fn listen<'a>(
        &mut self,
        seconds: f64,
        coming: impl Iterator<Item = (&'a PlayedSound, &'a Line)>,
    ) -> Option<(Vec<[f32; 2]>, Report)> {
        self.backend.kept()?;
        // The mix's last answers, and what each loop and layer is now.
        self.backend.update();
        self.tell_layers();
        for (entity, (emitter, voice)) in &self.emitters {
            let Some(emitter) = *emitter else { continue };
            let name = self.names.get(&voice.sound.id).cloned();
            let fact = Fact {
                held: voice.held,
                on: Some(entity.0.to_string()),
                at: voice
                    .place
                    .zip(self.ear)
                    .map(|((at, radius), ear)| kept::place(ear, at, radius)),
                volume: voice.volume,
                muffle: voice.muffle,
                ..kept::fact(
                    Kind::Loop,
                    name.unwrap_or_else(|| format!("{:?}", voice.sound)),
                )
            };
            self.backend.tell_emitter(emitter, fact);
        }
        let mut others: Vec<_> = coming
            .map(|(play, line)| {
                (
                    self.played(play, line),
                    "it was still on its way".to_owned(),
                )
            })
            .collect();
        for &id in self.unloaded.keys() {
            let kind = match (self.sounds.contains_key(&id), self.tracks.contains_key(&id)) {
                (false, false) if self.catalog.contains_key(&id) => Kind::Music,
                (false, false) => Kind::Loop,
                _ => continue,
            };
            others.push((
                kept::fact(kind, self.called(id)),
                Unheard::NotLoaded.to_string(),
            ));
        }
        let (near, voiced) = self.backend.loops();
        let volumes = self.volumes.unwrap_or([1.0; 3]);
        let mut listed: Vec<&str> = self.names.values().map(String::as_str).collect();
        listed.sort_unstable();
        let kept = self.backend.kept()?;
        Some(kept.heard(seconds, listed.into_iter(), volumes, near > voiced, others))
    }

    /// Say what the layers of the track that plays are, and how loud each is asked for.
    fn tell_layers(&mut self) {
        let Some((id, gains)) = &self.said_music else {
            return;
        };
        let Some(track) = self.tracks.get(id) else {
            return;
        };
        let name = self.names.get(id).cloned().unwrap_or_default();
        for (layer, own) in track.layers.iter().enumerate() {
            let fact = Fact {
                volume: gains.get(layer).copied().unwrap_or(0.0),
                ..kept::fact(Kind::Music, kept::layer_name(&name, own))
            };
            self.backend.tell_layer(track.id, layer, fact);
        }
    }

    /// The screen is at this second when the mix that is kept begins.
    pub(crate) fn begins(&mut self, seconds: f64) {
        if let Some(kept) = self.backend.kept() {
            kept.begins(seconds);
        }
    }

    /// Whether what a player would have heard is kept.
    pub(crate) fn keeps(&mut self) -> bool {
        self.backend.kept().is_some()
    }

    /// Say once that a loop or the music has been waiting for its recording.
    fn report_unloaded(&mut self, said: &Said<'_>) {
        let track = said.music.0.id;
        let music = (track != 0 && !self.tracks.contains_key(&track)).then_some(track);
        let sounds = &self.sounds;
        let loops = said.entities.values().map(|voice| voice.sound.id);
        for id in loops.filter(|id| !sounds.contains_key(id)).chain(music) {
            let since = *self.unloaded.entry(id).or_insert(said.seconds);
            if said.seconds - since >= PATIENCE {
                self.unloaded.insert(id, f64::INFINITY);
                let name = self.called(id);
                self.notices.push(format!(
                    "sound {name} is not heard: its recording is not loaded yet"
                ));
            }
        }
    }

    /// Say once that more loops are near than sound together.
    fn report_crowd(&mut self) {
        // Asking the mix reads its whole record, and a few loops are never too many.
        if self.crowded || self.emitters.len() <= self.loop_limit {
            return;
        }
        let (near, voiced) = self.backend.loops();
        if near > voiced {
            self.crowded = true;
            self.notices.push(format!(
                "{near} loops are near enough to hear, and only the {voiced} loudest sound: too many at once"
            ));
        }
    }

    /// What a proof outside the process reads: the mix's counts, the track's layers and what was said.
    fn record(&mut self) -> String {
        let heard = self.heard();
        let track = self
            .said_music
            .as_ref()
            .and_then(|(id, _)| self.names.get(id).cloned())
            .unwrap_or_default();
        let gains = self
            .said_music
            .as_ref()
            .map_or_else(Vec::new, |(_, gains)| gains.clone());
        let mut sounds: Vec<&String> = self
            .sounds
            .keys()
            .filter_map(|id| self.names.get(id))
            .collect();
        sounds.sort();
        format!(
            concat!(
                "{{\"pid\":{},\"started\":{},\"limited\":{},\"voices\":{},\"peak_voices\":{},",
                "\"voiced_emitters\":{},\"emitters\":{},\"track\":{:?},\"layers\":{:?},\"gains\":{:?},",
                "\"music_position\":{},\"frames\":{},\"clipped_frames\":{},\"sounds\":{:?},",
                "\"volumes\":{:?},\"longest_gap_ms\":{},\"quiet_longest_gap_ms\":{},",
                "\"longest_receive_ms\":{},\"loads\":{},\"findings\":{:?}}}"
            ),
            process(),
            heard.started,
            heard.limited,
            heard.voices,
            heard.peak_voices,
            heard.voiced_emitters,
            self.emitters.len(),
            track,
            heard.layers,
            gains,
            heard.music_position.map_or(-1, i64::from),
            heard.frames,
            heard.clipped_frames,
            sounds,
            self.volumes.unwrap_or([0.0; 3]),
            self.timing.longest_gap(),
            self.timing.quiet_longest_gap(),
            self.timing.longest_receive,
            self.timing.loads(),
            self.findings,
        )
    }

    /// The loop of a thing that did not come to be ends, and any other goes on.
    #[cfg(feature = "multiplayer")]
    pub(super) fn renumber(
        &mut self,
        renumbered: &crate::game::multiplayer::prediction::births::Renumbered,
    ) {
        for (entity, (emitter, _)) in &self.emitters {
            if renumbered.of(*entity).is_none()
                && let Some(emitter) = *emitter
            {
                self.backend.end_emitter(emitter);
            }
        }
        renumbered.keys(&mut self.emitters);
    }

    fn entities(&mut self, entities: &BTreeMap<Entity, EntityVoice>) {
        let gone: Vec<Entity> = self
            .emitters
            .keys()
            .filter(|entity| !entities.contains_key(entity))
            .copied()
            .collect();
        for entity in gone {
            if let Some((Some(emitter), _)) = self.emitters.remove(&entity) {
                self.backend.end_emitter(emitter);
            }
        }
        for (&entity, voice) in entities {
            let settings = Voice {
                volume: voice.volume,
                pitch: voice.pitch,
                place: voice.place,
                muffle: voice.muffle,
            };
            match self.emitters.get_mut(&entity) {
                Some((Some(emitter), sent)) if sent.sound == voice.sound => {
                    if *sent != *voice {
                        if (sent.volume, sent.pitch, sent.place, sent.muffle)
                            != (voice.volume, voice.pitch, voice.place, voice.muffle)
                        {
                            self.backend.set_emitter(*emitter, settings);
                        }
                        if sent.held != voice.held {
                            self.backend.hold_emitter(*emitter, voice.held);
                        }
                        *sent = *voice;
                    }
                }
                _ => {
                    if let Some((Some(emitter), _)) = self.emitters.remove(&entity) {
                        self.backend.end_emitter(emitter);
                    }
                    let emitter = self.sounds.get(&voice.sound.id).and_then(|&sound| {
                        let emitter = self.backend.start_emitter(sound, settings)?;
                        if voice.held {
                            self.backend.hold_emitter(emitter, true);
                        }
                        Some(emitter)
                    });
                    // A sound not yet loaded is tried again in the next picture.
                    if let Some(started) = emitter {
                        self.emitters.insert(entity, (emitter, *voice));
                        if self.backend.kept().is_some() {
                            let name = self.names.get(&voice.sound.id).cloned();
                            let name = name.unwrap_or_else(|| format!("{:?}", voice.sound));
                            let fact = Fact {
                                on: Some(entity.0.to_string()),
                                ..kept::fact(Kind::Loop, name)
                            };
                            self.backend.tell_emitter(started, fact);
                        }
                    }
                }
            }
        }
    }

    fn music(&mut self, (track, gains, fade): (crate::MusicAsset, [f32; 4], f32)) {
        let fade = if fade.is_finite() { fade.max(0.0) } else { 0.0 };
        if track.is_silence() {
            if self.said_music.as_ref().is_some_and(|(id, _)| *id != 0) {
                let _silent = self.backend.music(None, &[], fade);
            }
            self.said_music = Some((0, Vec::new()));
            return;
        }
        let Some(registered) = self.tracks.get(&track.id) else {
            return;
        };
        let count = registered.layers.len().clamp(1, 4);
        let gains = gains[..count].to_vec();
        if self.said_music.as_ref() == Some(&(track.id, gains.clone())) {
            return;
        }
        let id = registered.id;
        if let Err(error) = self.backend.music(Some(id), &gains, fade) {
            self.note(format!("music {track:?}: {error}"));
        }
        self.said_music = Some((track.id, gains));
        if self.backend.kept().is_some() {
            self.tell_layers();
        }
    }

    pub(crate) fn heard(&mut self) -> Heard {
        let mut heard = self.backend.heard();
        if let Some((track, _)) = &self.said_music
            && let Some(registered) = self.tracks.get(track)
        {
            heard.layers.clone_from(&registered.layers);
        }
        heard.volumes = self.volumes.unwrap_or([1.0; 3]);
        heard
    }

    pub(crate) fn pull(&mut self, frames: usize) -> Option<Vec<[f32; 2]>> {
        self.backend.pull(frames)
    }

    /// Whether the mix goes to nobody on purpose, as in a run without a window.
    #[cfg(feature = "dev")]
    pub(crate) fn is_unheard(&self) -> bool {
        self.backend.is_unheard()
    }
}

/// Who hears the mix of a game on this machine.
#[derive(Clone, Debug, Default)]
#[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
pub(crate) enum Hearer {
    /// Whoever sits at the machine, through its output device.
    #[default]
    Speakers,
    /// A proof, through a silenced device.
    Tap(Tap),
    /// Nobody. No device opens, and the mix runs on the screen's clock, so that its counts still
    /// say what a player would have heard.
    #[cfg_attr(
        not(target_os = "macos"),
        expect(dead_code, reason = "only a Mac run has no window")
    )]
    Nobody,
}

/// The mix that a device plays, with one beside it that is kept while the tools are at the game.
#[cfg(all(
    feature = "play",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
fn and_kept(device: Box<dyn Backend>, keeps: bool) -> Box<dyn Backend> {
    #[cfg(feature = "dev")]
    if keeps && let Ok(kept) = Mixer::unheard() {
        return Box::new(twin::Twin::new(device, kept));
    }
    #[cfg(not(feature = "dev"))]
    let _: bool = keeps;
    device
}

/// Give a live shell's screen its mix: the device its [`Hearer`] needs, and the catalog's products
/// from the store.
#[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
pub(crate) fn attach(
    speaker: &mut super::Speaker,
    sounds: &[String],
    tracks: &[(String, Vec<String>)],
    store: Option<&std::path::Path>,
    deep: bool,
    keeps: bool,
) {
    if sounds.is_empty() && tracks.is_empty() {
        return;
    }
    let Some(store) = store else {
        return;
    };
    let tap = match &speaker.hearer {
        Hearer::Speakers => None,
        Hearer::Tap(tap) => Some(tap.clone()),
        Hearer::Nobody => {
            if let Ok(mixer) = Mixer::unheard() {
                let products = Box::new(store::Loader::ahead(store.to_path_buf()));
                let output = Output::new(Box::new(mixer), products, sounds, tracks, deep);
                speaker.output = Some(output);
            }
            return;
        }
    };
    let Ok((handle, mix)) = thrum_audio::Handle::new(mixer::config()) else {
        return;
    };
    let mixer = Mixer::with(handle, mixer::Sink::Apple(apple::Device::new(mix, tap)));
    speaker.output = Some(Output::new(
        and_kept(Box::new(mixer), keeps),
        Box::new(store::Loader::start(store.to_path_buf())),
        sounds,
        tracks,
        deep,
    ));
}

fn watched(sounds: &[String], tracks: &[(String, Vec<String>)]) -> Vec<(String, bool)> {
    sounds
        .iter()
        .map(|sound| (sound.clone(), false))
        .chain(tracks.iter().map(|(track, _)| (track.clone(), true)))
        .collect()
}

fn bits<const N: usize>(values: &[f32; N]) -> [u32; N] {
    values.map(f32::to_bits)
}

/// Give a Chrome screen the page's mix and the catalog's products from the served store.
#[cfg(all(feature = "play", target_arch = "wasm32"))]
pub(crate) fn attach(
    speaker: &mut super::Speaker,
    sounds: &[String],
    tracks: &[(String, Vec<String>)],
    cooked: Option<&thrum_asset_gpu::CookedSource>,
    deep: bool,
    keeps: bool,
) {
    if sounds.is_empty() && tracks.is_empty() {
        return;
    }
    let Some(thrum_asset_gpu::CookedSource::Remote(feed)) = cooked else {
        return;
    };
    let Some(mixer) = web::WebMixer::from_page() else {
        return;
    };
    speaker.output = Some(Output::new(
        and_kept(Box::new(mixer), keeps),
        Box::new(web::Feed::new(feed.clone())),
        sounds,
        tracks,
        deep,
    ));
}

/// A catalog's layer list against a cooked track's: a track with no list has one unnamed layer.
pub(crate) fn layers_agree(catalog: &[String], cooked: &[String]) -> bool {
    if catalog.is_empty() {
        cooked.iter().all(String::is_empty) && cooked.len() <= 1
    } else {
        catalog == cooked
    }
}

pub(crate) fn refusal(track: &str, catalog: &[String], store: &[String]) -> String {
    format!(
        "T0615: music {track:?}: the game was built with layers {catalog:?}, but the cooked store has {store:?}. Cook the store and rebuild the game together with `thrum run`."
    )
}

pub(crate) use mixer::Mixer;

mod mixer {
    use thrum_audio::{
        Config, EmitterId, Fate, Handle, Listener, MusicId, Place, Play, SoundId, VoiceSettings,
        Volumes,
    };

    use thrum_audio::{PlayNumber, Source};
    use thrum_hearing::Fact;

    use super::{Answer, Backend, Ear, Heard, Kept, LOOPS, Unheard, Voice};

    /// Where the mix's frames go.
    pub(crate) enum Sink {
        /// No device: a test pulls the frames.
        Buffer(Box<Kept>),
        /// No device: the mix runs on the screen's clock.
        Unheard(Box<Kept>),
        #[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
        Apple(super::apple::Device),
    }

    /// AUDIO's handle and its sink.
    pub(crate) struct Mixer {
        handle: Handle,
        sink: Sink,
        sounds: Vec<SoundId>,
        tracks: Vec<MusicId>,
        emitters: Vec<Option<EmitterId>>,
        answers: Vec<Answer>,
        /// The number of the last play.
        last: Option<PlayNumber>,
    }

    /// The mix of an SDK game: AUDIO's own, with room for the loops of a 3D scene.
    pub(super) fn config() -> Config {
        Config {
            emitters: LOOPS[1],
            echo: true,
            ..Config::default()
        }
    }

    impl Mixer {
        /// A mix rendered to a buffer, pulling from the start.
        pub(crate) fn buffer() -> Result<Self, String> {
            let (handle, mix) = Handle::new(config()).map_err(|e| e.to_string())?;
            Ok(Self::with(handle, Sink::Buffer(Box::new(Kept::new(mix)))))
        }

        /// A mix that keeps up with the screen's clock and that no device plays.
        pub(crate) fn unheard() -> Result<Self, String> {
            let (handle, mix) = Handle::new(config()).map_err(|e| e.to_string())?;
            Ok(Self::with(handle, Sink::Unheard(Box::new(Kept::new(mix)))))
        }

        pub(crate) fn with(handle: Handle, sink: Sink) -> Self {
            Self {
                handle,
                sink,
                sounds: Vec::new(),
                tracks: Vec::new(),
                emitters: Vec::new(),
                answers: Vec::new(),
                last: None,
            }
        }
    }

    fn settings(voice: Voice) -> VoiceSettings {
        VoiceSettings {
            volume: if voice.volume.is_finite() {
                voice.volume.clamp(0.0, 1.0)
            } else {
                0.0
            },
            pitch: if voice.pitch.is_finite() {
                voice.pitch.clamp(0.5, 2.0)
            } else {
                1.0
            },
            place: voice.place.map(|(position, radius)| Place {
                position,
                radius: radius.max(f32::EPSILON),
            }),
            muffle: voice.muffle,
        }
    }

    impl Backend for Mixer {
        fn add_sound(&mut self, product: &[u8]) -> Result<usize, String> {
            let sound = self
                .handle
                .add_cooked_sound(product)
                .map_err(|e| e.to_string())?;
            self.sounds.push(sound);
            Ok(self.sounds.len() - 1)
        }

        fn replace_sound(&mut self, sound: usize, product: &[u8]) -> Result<(), String> {
            self.handle
                .replace_cooked_sound(self.sounds[sound], product)
                .map_err(|e| e.to_string())
        }

        fn add_music(&mut self, product: &[u8]) -> Result<usize, String> {
            let track = self.handle.add_music(product).map_err(|e| e.to_string())?;
            self.tracks.push(track);
            Ok(self.tracks.len() - 1)
        }

        fn replace_music(&mut self, track: usize, product: &[u8]) -> Result<(), String> {
            self.handle
                .replace_music(self.tracks[track], product)
                .map_err(|e| e.to_string())
        }

        fn play(&mut self, sound: usize, voice: Voice, limit: Option<u16>, event: u64) {
            let mut play = Play::new(self.sounds[sound], event);
            play.settings = settings(voice);
            play.limit = limit.and_then(|limit| std::num::NonZeroUsize::new(limit.into()));
            self.last = Some(self.handle.play(play));
        }

        fn start_emitter(&mut self, sound: usize, voice: Voice) -> Option<usize> {
            let emitter = self
                .handle
                .start_emitter(self.sounds[sound], settings(voice))
                .ok()?;
            if let Some(free) = self.emitters.iter().position(Option::is_none) {
                self.emitters[free] = Some(emitter);
                Some(free)
            } else {
                self.emitters.push(Some(emitter));
                Some(self.emitters.len() - 1)
            }
        }

        fn set_emitter(&mut self, emitter: usize, voice: Voice) {
            if let Some(Some(id)) = self.emitters.get(emitter) {
                self.handle.set_emitter(*id, settings(voice));
            }
        }

        fn hold_emitter(&mut self, emitter: usize, held: bool) {
            if let Some(Some(id)) = self.emitters.get(emitter) {
                self.handle.hold_emitter(*id, held);
            }
        }

        fn end_emitter(&mut self, emitter: usize) {
            if let Some(slot) = self.emitters.get_mut(emitter)
                && let Some(id) = slot.take()
            {
                self.handle.end_emitter(id);
                if let Some(kept) = self.kept() {
                    kept.ended(Source::Emitter(id.number()));
                }
            }
        }

        fn loop_limit(&mut self, limit: usize) {
            self.handle.set_emitter_limit(limit);
        }

        fn listener(&mut self, ear: Ear) {
            self.handle.set_listener(Listener {
                position: ear.at,
                right: ear.right,
                near: ear.near,
                air: ear.air,
            });
        }

        fn echo(&mut self, echo: Option<super::Echo>) {
            self.handle.set_echo(echo.map(|echo| thrum_audio::Echo {
                size: echo.size,
                answers: echo.answers,
                wash: echo.wash,
                tail: echo.tail,
                treble: echo.treble,
                ragged: echo.ragged,
            }));
        }

        fn music(&mut self, track: Option<usize>, gains: &[f32], fade: f32) -> Result<(), String> {
            self.handle
                .say_music_layers(
                    track.map(|track| self.tracks[track]),
                    gains,
                    f64::from(fade),
                )
                .map_err(|e| e.to_string())
        }

        fn volumes(&mut self, [master, music, effects]: [f32; 3]) {
            self.handle.set_volumes(Volumes {
                master,
                music,
                effects,
            });
        }

        fn run_to(&mut self, seconds: f64) {
            if let Sink::Unheard(kept) = &mut self.sink {
                kept.run_to(seconds);
            }
        }

        fn kept(&mut self) -> Option<&mut Kept> {
            match &mut self.sink {
                Sink::Buffer(kept) | Sink::Unheard(kept) => Some(kept),
                #[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
                Sink::Apple(_) => None,
            }
        }

        fn tell_play(&mut self, event: u64, fact: Fact) {
            let last = self.last;
            if let (Some(number), Some(kept)) = (last, self.kept()) {
                kept.played(Source::Play(number), event, fact);
            }
        }

        fn tell_emitter(&mut self, emitter: usize, fact: Fact) {
            let id = self.emitters.get(emitter).copied().flatten();
            if let (Some(id), Some(kept)) = (id, self.kept()) {
                kept.tell(Source::Emitter(id.number()), fact);
            }
        }

        fn tell_layer(&mut self, track: usize, layer: usize, fact: Fact) {
            let track = self.tracks[track];
            if let Some(kept) = self.kept() {
                kept.tell(Source::Music(track, layer), fact);
            }
        }

        fn update(&mut self) {
            self.handle.update();
            let answers = &mut self.answers;
            let first = answers.len();
            self.handle.read_outcomes(|outcome| {
                let why = match outcome.fate {
                    Fate::Started => None,
                    Fate::Limit | Fate::Pool | Fate::QueueFull => Some(Unheard::TooMany),
                    // A place that is no number is nowhere near.
                    Fate::OutOfRange | Fate::BadValue => Some(Unheard::OutOfRange),
                    Fate::NothingPulling | Fate::Interrupted => Some(Unheard::NoDevice),
                };
                answers.push((outcome.event, why));
            });
            let kept = match &mut self.sink {
                Sink::Buffer(kept) | Sink::Unheard(kept) => kept,
                #[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
                Sink::Apple(_) => return,
            };
            for &(event, why) in &self.answers[first..] {
                kept.answered(event, why);
            }
        }

        fn answers(&mut self) -> Vec<Answer> {
            std::mem::take(&mut self.answers)
        }

        fn loops(&mut self) -> (usize, usize) {
            let record = self.handle.record();
            (record.eligible_emitters, record.voiced_emitters)
        }

        fn heard(&mut self) -> Heard {
            self.update();
            let record = self.handle.record();
            Heard {
                samples: Vec::new(),
                started: record.plays(Fate::Started),
                limited: record.plays(Fate::Limit),
                voices: record.voices,
                peak_voices: record.peak_voices,
                voiced_emitters: record.voiced_emitters,
                layers: Vec::new(),
                music_position: record.music_position,
                frames: record.frames,
                clipped_frames: record.clipped_frames,
                volumes: [1.0; 3],
                loops_in_range: record.eligible_emitters,
                playing: record.pulling,
            }
        }

        #[cfg(all(
            feature = "dev",
            feature = "play",
            any(target_os = "macos", target_os = "ios")
        ))]
        fn is_unheard(&self) -> bool {
            matches!(self.sink, Sink::Unheard(_))
        }

        fn wants_record(&self) -> bool {
            match &self.sink {
                Sink::Buffer(_) | Sink::Unheard(_) => false,
                #[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
                Sink::Apple(device) => device.tapped,
            }
        }

        fn set_record(&mut self, record: String) {
            #[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
            if let Sink::Apple(device) = &self.sink {
                device.set_record(record);
            }
            #[cfg(not(all(feature = "play", any(target_os = "macos", target_os = "ios"))))]
            drop(record);
        }

        fn pull(&mut self, frames: usize) -> Option<Vec<[f32; 2]>> {
            match &mut self.sink {
                Sink::Buffer(kept) => Some(kept.mix(frames).to_vec()),
                Sink::Unheard(_) => None,
                #[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
                Sink::Apple(_) => None,
            }
        }
    }
}

mod kept;
#[cfg(all(
    feature = "dev",
    feature = "play",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
mod twin;

#[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
pub(crate) mod apple;
#[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
pub(crate) use apple::Tap;
#[cfg(all(feature = "play", any(target_os = "macos", target_os = "ios")))]
pub(crate) mod store;
#[cfg(all(feature = "play", target_arch = "wasm32"))]
pub(crate) mod web;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::{Instant, Timing};
    use std::time::Duration;

    /// A load's picture records the gaps on both sides of it, and those gaps leave the quiet
    /// baseline, so a proof judges a load against the pictures that border none.
    #[test]
    fn a_load_keeps_its_gaps_apart_from_the_quiet_ones() {
        let mut timing = Timing::default();
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        timing.picture(at(0), 0.0, true);
        timing.picture(at(20), 0.0, false);
        timing.picture(at(40), 0.0, false);
        timing.picture(at(340), 0.5, true);
        assert_eq!(timing.loads.back().map(|load| load.after), Some(None));
        timing.picture(at(500), 0.0, false);
        timing.picture(at(520), 0.0, false);
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let loads: Vec<_> = timing.loads.iter().collect();
        assert_eq!(loads.len(), 2);
        assert_eq!((loads[0].number, loads[1].number), (1, 2));
        assert!(near(loads[0].before, 0.0) && near(loads[0].after.unwrap_or(-1.0), 20.0));
        assert!(near(loads[1].before, 300.0) && near(loads[1].after.unwrap_or(-1.0), 160.0));
        assert!(near(loads[1].receive, 0.5));
        assert!(timing.loads().starts_with("[[1,0,20"), "{}", timing.loads());
        assert!((timing.longest_gap() - 300.0).abs() < 0.01);
        assert!((timing.quiet_longest_gap() - 20.0).abs() < 0.01);
        assert!((timing.longest_receive - 0.5).abs() < 0.001);
    }

    /// A track saved with the game's own layers again leaves no refused one for the rebuilt game.
    #[test]
    fn a_track_saved_right_again_forgets_the_refused_one() {
        let track = |file: &str| super::Product {
            name: "music/fight".to_owned(),
            music: true,
            bytes: std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/sound")
                    .join(file),
            )
            .expect("a cooked fixture")
            .into(),
        };
        let layers = ["calm", "hunt", "boss", "drums"]
            .map(str::to_owned)
            .to_vec();
        let mut output = super::Output::new(
            Box::new(super::Mixer::buffer().expect("a mix")),
            Box::new(super::Given(vec![track("music-fight.music")])),
            &[],
            &[("music/fight".to_owned(), layers)],
            false,
        );
        output.receive();
        output.give(vec![track("music-night.music")]);
        output.receive();
        assert_eq!((output.refused.len(), output.findings.len()), (1, 1));
        output.give(vec![track("music-fight.music")]);
        output.receive();
        assert_eq!((output.refused.len(), output.findings.len()), (0, 1));
    }

    /// The hum of a rocket that a guess fired goes on when the rocket gets another number, and that of one that was
    /// never fired ends.
    #[cfg(feature = "multiplayer")]
    #[test]
    fn a_loop_goes_with_its_thing_to_its_new_number() {
        use super::super::EntityVoice;
        use crate::{Entity, SoundAsset, game::multiplayer::prediction::births::Renumbered};

        const HUM: SoundAsset = SoundAsset::new("sounds/hum");
        let hum = super::Product {
            name: "sounds/hum".to_owned(),
            music: false,
            bytes: std::fs::read(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/fixtures/sound/sounds-hum.sound"),
            )
            .expect("a cooked fixture")
            .into(),
        };
        let mut output = super::Output::new(
            Box::new(super::Mixer::buffer().expect("a mix")),
            Box::new(super::Given(vec![hum])),
            &["sounds/hum".to_owned()],
            &[],
            false,
        );
        output.receive();
        let voice = EntityVoice {
            sound: HUM,
            volume: 1.0,
            pitch: 1.0,
            place: None,
            muffle: 0.0,
            held: false,
        };
        let [own, stray, others] = [3, 4, 5].map(Entity);
        output.entities(&[(own, voice), (stray, voice)].into());
        let playing = |output: &super::Output, entity| output.emitters.get(&entity)?.0;
        let hum = playing(&output, own);
        assert!(hum.is_some());
        let now = [(own, Some(others)), (stray, None)].into();
        output.renumber(&Renumbered::new(now, &[own, others]));
        assert_eq!(playing(&output, others), hum);
        assert_eq!(output.emitters.len(), 1);
        output.entities(&[(own, voice), (others, voice)].into());
        assert_eq!(playing(&output, others), hum);
        assert_ne!(playing(&output, own), hum);
    }

    /// A run without a window opens no device, and its mix keeps up with the screen's clock.
    #[cfg(all(feature = "play", feature = "dev", target_os = "macos"))]
    #[test]
    fn a_mix_that_nobody_hears_runs_on_the_screens_clock() {
        use super::Backend;

        let mut mixer = super::Mixer::unheard().expect("a mix");
        for picture in 1..=30 {
            mixer.run_to(f64::from(picture) / 60.0);
        }
        mixer.update();
        assert!(mixer.is_unheard());
        let half_a_second = u64::from(thrum_audio::SAMPLE_RATE) / 2;
        assert!(mixer.heard().frames.abs_diff(half_a_second) <= 30);
    }

    /// The flag an iPhone's shell sets stops the output and starts it again.
    #[cfg(all(feature = "play", target_os = "macos"))]
    #[test]
    fn an_app_off_the_screen_is_quiet_until_it_returns() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use thrum_audio::output::AppleOutput;

        static ON_SCREEN: AtomicBool = AtomicBool::new(true);
        let (handle, mix) = thrum_audio::Handle::new(thrum_audio::Config::default()).unwrap();
        let make = move || {
            let output = AppleOutput::stand_in(mix);
            output.stand_in_set_device(1, true, true, false);
            output.stand_in_set_default(Some(1), false);
            output
        };
        let _device = super::apple::Device::serving(make, None, &ON_SCREEN);
        let wait = |pulling: bool| {
            let since = Instant::now();
            while handle.record().pulling != pulling {
                assert!(since.elapsed() < Duration::from_secs(5), "{pulling}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait(true);
        for _ in 0..2 {
            ON_SCREEN.store(false, Ordering::Release);
            wait(false);
            ON_SCREEN.store(true, Ordering::Release);
            wait(true);
        }
    }
}
