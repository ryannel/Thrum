//! Sound is presentation: a sound that happens, a sound a thing makes, and music.
//!
//! Frame functions say what should be heard. Each picture the screen turns that into the calls of
//! the `AUDIO` mix: one play for each call of [`Audio::play`], one emitter for each sounding
//! entity, and the music this screen says. Nothing heard changes the world.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
};

use crate::{
    Data, Entity, Num, Vec2,
    data::{DataReader, DataWriter, InvalidData, schema_id},
    frame::{EventCursor, FrameArgument, FrameContext},
    num,
};

#[cfg(feature = "sound")]
pub(crate) mod output;

pub use crate::frame::look::SoundAsset;

/// How far a sound played at a place carries when it does not say, in world units.
///
/// ```
/// assert!(thrum::HEARD_WITHIN > 0.0);
/// ```
pub const HEARD_WITHIN: f32 = 32.0;

/// Where the pan softens near the listener, in world units.
const LISTENER_NEAR: f32 = 1.0;

/// One cooked music track and the names of its layers, in their order.
///
/// ```
/// const NIGHT: thrum::MusicAsset = thrum::MusicAsset::new("music/night", &["calm", "boss"]);
/// assert_eq!(NIGHT.layers(), ["calm", "boss"]);
/// ```
#[derive(Clone, Copy)]
pub struct MusicAsset {
    pub(crate) id: u128,
    pub(crate) label: Option<&'static str>,
    pub(crate) layers: &'static [&'static str],
}

impl MusicAsset {
    /// No music: saying it fades the music out.
    ///
    /// ```
    /// fn quiet(mut music: thrum::Screen<thrum::Music>) { music.track = thrum::MusicAsset::SILENCE; }
    /// ```
    pub const SILENCE: Self = Self {
        id: 0,
        label: None,
        layers: &[],
    };

    /// Name a track of the asset catalog with the layer names its `Music(..)` file lists.
    ///
    /// ```
    /// const DUSK: thrum::MusicAsset = thrum::MusicAsset::new("music/dusk", &[]);
    /// ```
    pub const fn new(name: &'static str, layers: &'static [&'static str]) -> Self {
        Self {
            id: schema_id(name, &[]),
            label: Some(name),
            layers,
        }
    }

    /// The layer names in the order the catalog lists them. A track of one recording has none.
    ///
    /// ```
    /// assert!(thrum::MusicAsset::new("music/dusk", &[]).layers().is_empty());
    /// ```
    pub const fn layers(self) -> &'static [&'static str] {
        self.layers
    }

    /// The track's catalog name, or `None` for silence.
    ///
    /// ```
    /// assert_eq!(thrum::MusicAsset::new("music/dusk", &[]).name(), Some("music/dusk"));
    /// ```
    pub const fn name(self) -> Option<&'static str> {
        self.label
    }

    pub(crate) const fn is_silence(self) -> bool {
        self.id == 0
    }
}

impl std::fmt::Debug for MusicAsset {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.label {
            Some(label) => output.write_str(label),
            None if self.is_silence() => output.write_str("silence"),
            None => write!(output, "{:032x}", self.id),
        }
    }
}

impl PartialEq for MusicAsset {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Data for MusicAsset {
    const SCHEMA: &'static str = "thrum::MusicAsset";
    const MAX_ENCODED_BYTES: usize = 16;

    fn same_encoding(&self, other: &Self) -> bool {
        self == other
    }

    fn write(&self, writer: &mut DataWriter<'_, '_>) {
        self.id.write(writer);
    }

    #[cfg(feature = "dev")]
    fn dev_read(&self) -> crate::dev::FieldValue {
        format!("0x{:032x}", self.id).into()
    }

    #[cfg(feature = "dev")]
    fn dev_decode(value: &crate::dev::FieldValue) -> crate::Result<Self> {
        let name = value
            .as_str()
            .ok_or_else(|| crate::Error::invalid(Self::SCHEMA, "expected a track name"))?;
        let id = if let Some(hex) = name.strip_prefix("0x") {
            u128::from_str_radix(hex, 16)
                .map_err(|_| crate::Error::invalid(Self::SCHEMA, "invalid track identity"))?
        } else {
            schema_id(name, &[])
        };
        Ok(Self {
            id,
            label: None,
            layers: &[],
        })
    }

    fn read(reader: &mut DataReader<'_, '_>) -> Result<Self, InvalidData> {
        Ok(Self {
            id: u128::read(reader)?,
            label: None,
            layers: &[],
        })
    }
}

/// One layer of a layered track: its place in the `Music(..)` file's list.
///
/// ```
/// const BOSS: thrum::MusicLayer = thrum::MusicLayer::new("music/night", 1);
/// assert_eq!(BOSS.index(), 1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MusicLayer {
    pub(crate) track: u128,
    pub(crate) index: u8,
}

impl MusicLayer {
    /// Name the layer at `index` of a track's list.
    ///
    /// ```
    /// const CALM: thrum::MusicLayer = thrum::MusicLayer::new("music/night", 0);
    /// ```
    pub const fn new(track: &'static str, index: u8) -> Self {
        Self {
            track: schema_id(track, &[]),
            index,
        }
    }

    /// The layer's place in its track's list.
    ///
    /// ```
    /// assert_eq!(thrum::MusicLayer::new("music/night", 2).index(), 2);
    /// ```
    pub const fn index(self) -> u8 {
        self.index
    }
}

/// A sound a thing makes: heard while the entity exists and is enabled.
///
/// ```
/// let hum = thrum::Sound::looping(thrum::SoundAsset::new("sounds/hum")).radius(14.0).volume(0.5);
/// ```
#[derive(crate::Component)]
pub struct Sound {
    pub(crate) asset: SoundAsset,
    pub(crate) volume: Num,
    pub(crate) pitch: Num,
    pub(crate) radius: Option<Num>,
    pub(crate) placed: bool,
}

impl Sound {
    /// Loop a sound for as long as its entity exists.
    ///
    /// ```
    /// let _hum = thrum::Sound::looping(thrum::SoundAsset::new("sounds/hum"));
    /// ```
    pub const fn looping(asset: SoundAsset) -> Self {
        Self {
            asset,
            volume: Num::ONE,
            pitch: Num::ONE,
            radius: None,
            placed: true,
        }
    }

    /// The distance at which the sound falls silent, in world units.
    ///
    /// ```
    /// let _near = thrum::Sound::looping(thrum::SoundAsset::new("sounds/hum")).radius(14.0);
    /// ```
    #[must_use]
    pub const fn radius(mut self, radius: f32) -> Self {
        self.radius = Some(num(radius));
        self
    }

    /// The sound's volume from 0 to 1.
    ///
    /// ```
    /// let _soft = thrum::Sound::looping(thrum::SoundAsset::new("sounds/hum")).volume(0.3);
    /// ```
    #[must_use]
    pub const fn volume(mut self, volume: f32) -> Self {
        self.volume = num(volume);
        self
    }

    /// The sound's speed from 0.5 to 2, which also sets its pitch.
    ///
    /// ```
    /// let _low = thrum::Sound::looping(thrum::SoundAsset::new("sounds/hum")).pitch(0.8);
    /// ```
    #[must_use]
    pub const fn pitch(mut self, pitch: f32) -> Self {
        self.pitch = num(pitch);
        self
    }

    /// Hear the sound as it is, wherever its entity stands.
    ///
    /// ```
    /// let _ui = thrum::Sound::looping(thrum::SoundAsset::new("sounds/hum")).everywhere();
    /// ```
    #[must_use]
    pub const fn everywhere(mut self) -> Self {
        self.placed = false;
        self
    }

    /// The sound this entity makes.
    ///
    /// ```
    /// let hum = thrum::SoundAsset::new("sounds/hum");
    /// assert_eq!(thrum::Sound::looping(hum).asset(), hum);
    /// ```
    pub const fn asset(&self) -> SoundAsset {
        self.asset
    }
}

/// The music this screen says should be playing, a screen value: take it as `Screen<Music>`.
///
/// ```
/// const NIGHT: thrum::MusicAsset = thrum::MusicAsset::new("music/night", &["calm", "hunt"]);
/// fn score(mut music: thrum::Screen<thrum::Music>) {
///     music.track = NIGHT;
///     music.layer(thrum::MusicLayer::new("music/night", 1), 0.5);
/// }
/// ```
#[derive(Clone, Debug)]
pub struct Music {
    /// The track that should be playing. A change cross-fades, and the same track again does nothing.
    ///
    /// ```
    /// fn read(value: thrum::Screen<thrum::Music>) -> thrum::MusicAsset { value.track }
    /// ```
    pub track: MusicAsset,
    /// Seconds a change of track or of a layer's volume takes.
    ///
    /// ```
    /// fn read(value: thrum::Screen<thrum::Music>) -> f32 { value.fade }
    /// ```
    pub fade: f32,
    layers: Vec<(u128, [f32; 4])>,
}

impl Default for Music {
    fn default() -> Self {
        Self {
            track: MusicAsset::SILENCE,
            fade: 1.0,
            layers: Vec::new(),
        }
    }
}

impl Music {
    /// Say one layer's volume, from 0 to 1. It stays until said again, and every layer of a
    /// track starts at 1. Saying the volume it is moving to changes nothing.
    ///
    /// ```
    /// fn calm(mut music: thrum::Screen<thrum::Music>) {
    ///     music.layer(thrum::MusicLayer::new("music/night", 1), 0.0);
    /// }
    /// ```
    pub fn layer(&mut self, layer: MusicLayer, volume: f32) {
        let volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let index = usize::from(layer.index).min(3);
        if let Some((_, gains)) = self
            .layers
            .iter_mut()
            .find(|(track, _)| *track == layer.track)
        {
            gains[index] = volume;
        } else {
            let mut gains = [1.0; 4];
            gains[index] = volume;
            self.layers.push((layer.track, gains));
        }
    }

    /// The volume last said for a layer, or 1 when none was said.
    ///
    /// ```
    /// let music = thrum::Music::default();
    /// assert_eq!(music.layer_volume(thrum::MusicLayer::new("music/night", 0)), 1.0);
    /// ```
    pub fn layer_volume(&self, layer: MusicLayer) -> f32 {
        self.gains(layer.track)[usize::from(layer.index).min(3)]
    }

    fn gains(&self, track: u128) -> [f32; 4] {
        self.layers
            .iter()
            .find(|(said, _)| *said == track)
            .map_or([1.0; 4], |(_, gains)| *gains)
    }
}

/// This machine's volumes, a local setting the SDK registers for every game with sound.
/// An options menu changes it through `Screen<Mix>`, and it is on the panel.
///
/// ```
/// fn louder(mut mix: thrum::Screen<thrum::Mix>) { mix.music = 1.0; }
/// ```
#[derive(crate::Settings)]
pub struct Mix {
    /// Every sound and the music.
    ///
    /// ```
    /// fn read(value: thrum::Screen<thrum::Mix>) -> f32 { value.master }
    /// ```
    #[slider(0.0..=1.0, default = 1.0, label = "Master volume")]
    pub master: f32,
    /// The music.
    ///
    /// ```
    /// fn read(value: thrum::Screen<thrum::Mix>) -> f32 { value.music }
    /// ```
    #[slider(0.0..=1.0, default = 0.8, label = "Music volume")]
    pub music: f32,
    /// Every sound that is not music.
    ///
    /// ```
    /// fn read(value: thrum::Screen<thrum::Mix>) -> f32 { value.effects }
    /// ```
    #[slider(0.0..=1.0, default = 1.0, label = "Effects volume")]
    pub effects: f32,
}

/// Play sounds from a frame function. A rule cannot take it: nothing heard changes the world.
///
/// ```
/// fn click(mut audio: thrum::Audio) { audio.play(thrum::SoundAsset::new("sounds/click")); }
/// ```
pub struct Audio<'a> {
    speaker: &'a RefCell<Speaker>,
}

impl Audio<'_> {
    /// Start one voice of a sound now, unless its `.limit(n)` voices are already sounding.
    ///
    /// ```
    /// fn hit(mut audio: thrum::Audio, at: thrum::Vec2) {
    ///     audio.play(thrum::SoundAsset::new("sounds/hit")).at(at).pitch_between(0.9, 1.1).limit(4);
    /// }
    /// ```
    pub fn play(&mut self, sound: SoundAsset) -> PlaySound<'_> {
        let mut speaker = self.speaker.borrow_mut();
        let index = speaker.queued.len();
        speaker.queued.push(PlayedSound {
            sound,
            at: None,
            radius: HEARD_WITHIN,
            volume: 1.0,
            pitch: 1.0,
            limit: None,
        });
        PlaySound {
            speaker: self.speaker,
            index,
        }
    }
}

/// One play being said: where, how loud and how many may sound at once.
///
/// ```
/// fn shot(mut audio: thrum::Audio) { audio.play(thrum::SoundAsset::new("sounds/shot")).volume(0.5); }
/// ```
pub struct PlaySound<'a> {
    speaker: &'a RefCell<Speaker>,
    index: usize,
}

#[expect(
    clippy::return_self_not_must_use,
    reason = "the play is said already, and each call only refines it"
)]
impl PlaySound<'_> {
    fn edit(self, change: impl FnOnce(&mut PlayedSound)) -> Self {
        change(&mut self.speaker.borrow_mut().queued[self.index]);
        self
    }

    /// Play the sound at a place in the world, so it falls off with distance and pans by side.
    ///
    /// ```
    /// fn near(mut audio: thrum::Audio) { audio.play(thrum::SoundAsset::new("sounds/hit")).at(thrum::vec2(3, 0)); }
    /// ```
    pub fn at(self, place: Vec2) -> Self {
        self.edit(|play| play.at = Some(place))
    }

    /// How far the sound carries from its place, in world units.
    ///
    /// ```
    /// fn far(mut audio: thrum::Audio) {
    ///     audio.play(thrum::SoundAsset::new("sounds/boom")).at(thrum::Vec2::ZERO).radius(60.0);
    /// }
    /// ```
    pub fn radius(self, radius: f32) -> Self {
        self.edit(|play| play.radius = radius.max(0.0))
    }

    /// The volume from 0 to 1.
    ///
    /// ```
    /// fn soft(mut audio: thrum::Audio) { audio.play(thrum::SoundAsset::new("sounds/hit")).volume(0.3); }
    /// ```
    pub fn volume(self, volume: f32) -> Self {
        self.edit(|play| play.volume = volume)
    }

    /// The speed from 0.5 to 2, which also sets the pitch.
    ///
    /// ```
    /// fn low(mut audio: thrum::Audio) { audio.play(thrum::SoundAsset::new("sounds/hit")).pitch(0.8); }
    /// ```
    pub fn pitch(self, pitch: f32) -> Self {
        self.edit(|play| play.pitch = pitch)
    }

    /// A pitch chosen on this screen between two values, so repeated hits differ.
    ///
    /// ```
    /// fn varied(mut audio: thrum::Audio) { audio.play(thrum::SoundAsset::new("sounds/hit")).pitch_between(0.9, 1.1); }
    /// ```
    pub fn pitch_between(self, low: f32, high: f32) -> Self {
        let pitch = {
            let mut speaker = self.speaker.borrow_mut();
            let fraction = speaker.next_fraction();
            low + (high - low) * fraction
        };
        self.edit(|play| play.pitch = pitch)
    }

    /// At most `voices` of this sound sound at once: a play asked for while they do is dropped,
    /// and one asked for once a voice has ended plays.
    ///
    /// ```
    /// fn hit(mut audio: thrum::Audio) { audio.play(thrum::SoundAsset::new("sounds/hit")).limit(4); }
    /// ```
    pub fn limit(self, voices: u16) {
        self.speaker.borrow_mut().queued[self.index].limit = Some(voices);
    }
}

impl FrameArgument for Audio<'_> {
    type Scratch = ();
    type Item<'a> = Audio<'a>;

    fn screen() -> Option<crate::frame::MakeValue> {
        Some(uses_sound())
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Audio<'a>> {
        Ok(Audio {
            speaker: context.speaker,
        })
    }
}

/// A screen value whose presence says that the game makes sound.
#[derive(Default)]
pub(crate) struct UsesSound;

fn uses_sound() -> crate::frame::MakeValue {
    fn make() -> RefCell<Box<dyn std::any::Any + Send>> {
        RefCell::new(Box::new(UsesSound))
    }
    (std::any::TypeId::of::<UsesSound>(), make)
}

impl crate::Shown<'_, Sound> {
    /// Turn one entity's sound up, down or off on this screen, for this picture.
    ///
    /// ```
    /// fn quiet(mut shown: thrum::Shown<thrum::Sound>, entity: thrum::Entity) {
    ///     shown.of(entity).volume(0.2);
    /// }
    /// ```
    pub fn of(&mut self, entity: Entity) -> ShownSound<'_> {
        ShownSound {
            entity,
            speaker: self.sounds,
        }
    }
}

impl FrameArgument for crate::Shown<'_, Sound> {
    type Scratch = ();
    type Item<'a> = crate::Shown<'a, Sound>;

    fn screen() -> Option<crate::frame::MakeValue> {
        Some(uses_sound())
    }

    fn item<'a>(
        (): &'a mut (),
        context: &'a FrameContext<'_>,
        _: &EventCursor,
    ) -> crate::Result<Self::Item<'a>> {
        Ok(crate::Shown::new(context))
    }
}

/// One entity's sound as this screen hears it in this picture.
///
/// ```
/// fn off(mut shown: thrum::Shown<thrum::Sound>, entity: thrum::Entity) { shown.of(entity).off(); }
/// ```
pub struct ShownSound<'a> {
    entity: Entity,
    speaker: &'a RefCell<Speaker>,
}

impl ShownSound<'_> {
    /// The volume this screen hears, from 0 to 1, in place of the sound's own.
    ///
    /// ```
    /// fn soft(sound: &mut thrum::ShownSound) { sound.volume(0.3); }
    /// ```
    pub fn volume(&mut self, volume: f32) -> &mut Self {
        self.speaker
            .borrow_mut()
            .shown
            .entry(self.entity)
            .or_default()
            .volume = Some(volume);
        self
    }

    /// The pitch this screen hears, from 0.5 to 2, in place of the sound's own.
    ///
    /// ```
    /// fn fast(sound: &mut thrum::ShownSound) { sound.pitch(1.5); }
    /// ```
    pub fn pitch(&mut self, pitch: f32) -> &mut Self {
        self.speaker
            .borrow_mut()
            .shown
            .entry(self.entity)
            .or_default()
            .pitch = Some(pitch);
        self
    }

    /// Silence the sound on this screen for this picture.
    ///
    /// ```
    /// fn mute(sound: &mut thrum::ShownSound) { sound.off(); }
    /// ```
    pub fn off(&mut self) -> &mut Self {
        self.volume(0.0)
    }
}

/// A sound a test screen's pictures started, with its place and volume.
///
/// ```
/// fn place(sound: &thrum::PlayedSound) -> Option<thrum::Vec2> { sound.at }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct PlayedSound {
    /// The sound played.
    ///
    /// ```
    /// fn read(value: &thrum::PlayedSound) -> thrum::SoundAsset { value.sound }
    /// ```
    pub sound: SoundAsset,
    /// Its place in the world, or `None` for a sound heard as it is.
    ///
    /// ```
    /// fn read(value: &thrum::PlayedSound) -> Option<thrum::Vec2> { value.at }
    /// ```
    pub at: Option<Vec2>,
    /// How far it carries from its place.
    ///
    /// ```
    /// fn read(value: &thrum::PlayedSound) -> f32 { value.radius }
    /// ```
    pub radius: f32,
    /// Its volume as said, from 0 to 1.
    ///
    /// ```
    /// fn read(value: &thrum::PlayedSound) -> f32 { value.volume }
    /// ```
    pub volume: f32,
    /// Its pitch as said, from 0.5 to 2.
    ///
    /// ```
    /// fn read(value: &thrum::PlayedSound) -> f32 { value.pitch }
    /// ```
    pub pitch: f32,
    /// How many voices of it may sound at once, if said.
    ///
    /// ```
    /// fn read(value: &thrum::PlayedSound) -> Option<u16> { value.limit }
    /// ```
    pub limit: Option<u16>,
}

/// An entity's sound as a test screen hears it now.
///
/// ```
/// fn loud(sound: &thrum::SoundingEntity) -> bool { sound.volume > 0.5 }
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct SoundingEntity {
    /// The entity making the sound.
    ///
    /// ```
    /// fn read(value: &thrum::SoundingEntity) -> thrum::Entity { value.entity }
    /// ```
    pub entity: Entity,
    /// The sound it makes.
    ///
    /// ```
    /// fn read(value: &thrum::SoundingEntity) -> thrum::SoundAsset { value.sound }
    /// ```
    pub sound: SoundAsset,
    /// Where it is heard from, or `None` when it is heard everywhere.
    ///
    /// ```
    /// fn read(value: &thrum::SoundingEntity) -> Option<thrum::Vec2> { value.at }
    /// ```
    pub at: Option<Vec2>,
    /// The volume heard on this screen, after `Shown<Sound>`.
    ///
    /// ```
    /// fn read(value: &thrum::SoundingEntity) -> f32 { value.volume }
    /// ```
    pub volume: f32,
    /// The pitch heard on this screen, after `Shown<Sound>`.
    ///
    /// ```
    /// fn read(value: &thrum::SoundingEntity) -> f32 { value.pitch }
    /// ```
    pub pitch: f32,
    /// Whether the world's pause holds it.
    ///
    /// ```
    /// fn read(value: &thrum::SoundingEntity) -> bool { value.held }
    /// ```
    pub held: bool,
}

/// The music a test screen says, with each layer's volume.
///
/// ```
/// fn silent(music: &thrum::PlayingMusic) -> bool { music.track == thrum::MusicAsset::SILENCE }
/// ```
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct PlayingMusic {
    /// The track said, or silence.
    ///
    /// ```
    /// fn read(value: &thrum::PlayingMusic) -> thrum::MusicAsset { value.track }
    /// ```
    pub track: MusicAsset,
    /// The volume said for each layer, in the order of the track's list.
    ///
    /// ```
    /// fn read(value: &thrum::PlayingMusic) -> Vec<f32> { value.layers.clone() }
    /// ```
    pub layers: Vec<f32>,
}

#[derive(Clone, Copy, Default)]
struct ShownSettings {
    volume: Option<f32>,
    pitch: Option<f32>,
}

/// What the world gives one sounding entity this picture.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct EntityVoice {
    pub(crate) sound: SoundAsset,
    pub(crate) volume: f32,
    pub(crate) pitch: f32,
    pub(crate) place: Option<([f32; 2], f32)>,
    pub(crate) held: bool,
}

/// The listener and volumes a picture ends with.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Surroundings {
    pub(crate) listener: [f32; 2],
    pub(crate) near: f32,
    pub(crate) volumes: [f32; 3],
}

/// What one picture says should be heard.
#[cfg(feature = "sound")]
pub(crate) struct Said<'a> {
    pub(crate) plays: &'a [(u64, PlayedSound)],
    pub(crate) entities: &'a BTreeMap<Entity, EntityVoice>,
    pub(crate) music: (MusicAsset, [f32; 4], f32),
    pub(crate) surroundings: Surroundings,
}

/// One screen's sound: what frame functions said this picture and what was heard before.
#[derive(Default)]
pub(crate) struct Speaker {
    queued: Vec<PlayedSound>,
    shown: HashMap<Entity, ShownSettings>,
    said: Vec<(u64, PlayedSound)>,
    pub(crate) played: Vec<PlayedSound>,
    entities: BTreeMap<Entity, EntityVoice>,
    music: Option<PlayingMusic>,
    seed: u64,
    next_event: u64,
    #[cfg(feature = "sound")]
    pub(crate) output: Option<output::Output>,
}

impl Speaker {
    fn next_fraction(&mut self) -> f32 {
        // A screen's own variation: SplitMix64, never the world's random.
        self.seed = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        #[expect(
            clippy::cast_precision_loss,
            reason = "24 random bits are an exact f32 fraction"
        )]
        let fraction = (z >> 40) as f32 / (1_u64 << 24) as f32;
        fraction
    }

    /// Start a picture: what was shown for the last one is forgotten.
    pub(crate) fn begin(&mut self) {
        self.queued.clear();
        self.shown.clear();
    }

    /// The sounds started since the last read.
    pub(crate) fn take_played(&mut self) -> Vec<PlayedSound> {
        std::mem::take(&mut self.played)
    }

    pub(crate) fn sounding(&self) -> Vec<SoundingEntity> {
        self.entities
            .iter()
            .map(|(&entity, voice)| SoundingEntity {
                entity,
                sound: voice.sound,
                at: voice.place.map(|([x, y], _)| Vec2 {
                    x: Num::from(x),
                    y: Num::from(y),
                }),
                volume: voice.volume,
                pitch: voice.pitch,
                held: voice.held,
            })
            .collect()
    }

    pub(crate) fn music(&self) -> PlayingMusic {
        self.music.clone().unwrap_or(PlayingMusic {
            track: MusicAsset::SILENCE,
            layers: Vec::new(),
        })
    }

    /// End a picture: gather what frame functions said and hand it to the output.
    pub(crate) fn finish(
        &mut self,
        world: &crate::runtime::State,
        page: &thrum_core::sim::PublicationPage,
        music: &Music,
        surroundings: Surroundings,
    ) {
        let held = crate::runtime::State::paused(world);
        let shown = &self.shown;
        let mut entities = BTreeMap::new();
        page.visit2::<crate::data::Stored<Sound>, crate::data::Stored<crate::Transform2d>>(
            |_, id, sound, at| {
                let Some(sound) = sound.map(|sound| &sound.0) else {
                    return;
                };
                let entity = Entity(id.0);
                if world.tree.is_disabled(entity) {
                    return;
                }
                let over = shown.get(&entity).copied().unwrap_or_default();
                let place = at.filter(|_| sound.placed).map(|at| {
                    let at = at.0.position;
                    (
                        [at.x.float(), at.y.float()],
                        sound.radius.map_or(HEARD_WITHIN, Num::float),
                    )
                });
                entities.insert(
                    entity,
                    EntityVoice {
                        sound: sound.asset,
                        volume: over.volume.unwrap_or(sound.volume.float()),
                        pitch: over.pitch.unwrap_or(sound.pitch.float()),
                        place,
                        held,
                    },
                );
            },
        );
        self.entities = entities;
        let mut said = std::mem::take(&mut self.said);
        said.clear();
        for play in self.queued.drain(..) {
            self.next_event += 1;
            said.push((self.next_event, play));
            self.played.push(play);
        }
        let gains = music.gains(music.track.id);
        let count = music.track.layers.len().max(1);
        self.music = Some(PlayingMusic {
            track: music.track,
            layers: if music.track.is_silence() {
                Vec::new()
            } else {
                gains[..count.min(4)].to_vec()
            },
        });
        #[cfg(feature = "sound")]
        if let Some(output) = &mut self.output {
            output.picture(&Said {
                plays: &said,
                entities: &self.entities,
                music: (music.track, gains, music.fade),
                surroundings,
            });
        }
        #[cfg(not(feature = "sound"))]
        let _ = surroundings;
        self.said = said;
    }
}

/// The listener a 2D camera gives: its centre, facing the screen with right to the right.
pub(crate) fn surroundings(camera: crate::Camera2d, mix: &Mix) -> Surroundings {
    Surroundings {
        listener: camera.centre,
        near: LISTENER_NEAR,
        volumes: [mix.master, mix.music, mix.effects],
    }
}
