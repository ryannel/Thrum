//! Sound is presentation: a sound that happens, a sound a thing makes, and music.
//!
//! Frame functions say what should be heard. Each picture the screen turns that into the calls of
//! the `AUDIO` mix: one play for each call of [`Audio::play`], one emitter for each sounding
//! entity, and the music this screen says. Nothing heard changes the world.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    panic::Location,
};

use crate::{
    Data, Entity, Num, Spot3d, Vec2, Vec3,
    data::{DataReader, DataWriter, InvalidData, schema_id},
    frame::{EventCursor, FrameArgument, FrameContext},
    num,
};

mod acoustics;
#[cfg(feature = "sound")]
mod heard;
#[cfg(feature = "sound")]
pub(crate) mod output;
mod place;
mod unheard;

pub use acoustics::Acoustics;
pub(crate) use acoustics::Place;
#[cfg(feature = "sound")]
pub use heard::{Heard, HeardSound};
pub(crate) use place::Ear;
pub use place::SoundSpot;
use place::Spot;
pub use unheard::{Unheard, UnheardSound};

pub use crate::frame::look::SoundAsset;

/// How far a sound played at a place carries when it does not say, in world units.
///
/// ```
/// assert!(thrum::HEARD_WITHIN > 0.0);
/// ```
pub const HEARD_WITHIN: f32 = 32.0;

/// Metres that sound goes in a second, for [`PlaySound::travels`].
const SPEED: f64 = 343.0;

/// The most sounds on their way at once.
const TRAVELLING: usize = 128;

/// The most plays kept for a reader that may never come.
const KEPT: usize = 1024;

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

    /// The distance at which the sound falls silent, in world units. `f32::INFINITY` keeps its
    /// level at any distance.
    ///
    /// ```
    /// let _near = thrum::Sound::looping(thrum::SoundAsset::new("sounds/hum")).radius(14);
    /// ```
    #[must_use]
    pub fn radius(mut self, radius: impl Into<Num>) -> Self {
        // The world keeps finite numbers only.
        self.radius = Some(num(radius.into().float().min(f32::MAX)));
        self
    }

    /// The sound's volume from 0 to 1.
    ///
    /// ```
    /// let _soft = thrum::Sound::looping(thrum::SoundAsset::new("sounds/hum")).volume(0.3);
    /// ```
    #[must_use]
    pub fn volume(mut self, volume: impl Into<Num>) -> Self {
        self.volume = volume.into();
        self
    }

    /// The sound's speed from 0.5 to 2, which also sets its pitch.
    ///
    /// ```
    /// let _low = thrum::Sound::looping(thrum::SoundAsset::new("sounds/hum")).pitch(0.8);
    /// ```
    #[must_use]
    pub fn pitch(mut self, pitch: impl Into<Num>) -> Self {
        self.pitch = pitch.into();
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
    #[track_caller]
    pub fn play(&mut self, sound: SoundAsset) -> PlaySound<'_> {
        let mut speaker = self.speaker.borrow_mut();
        let index = speaker.queued.len();
        let line = Line {
            function: speaker.speaking,
            at: Location::caller(),
            #[cfg(feature = "sound")]
            by: None,
        };
        speaker.queued.push(Queued {
            sound: PlayedSound {
                sound,
                at: None,
                at3d: None,
                radius: HEARD_WITHIN,
                volume: 1.0,
                pitch: 1.0,
                limit: None,
                muffle: 0.0,
            },
            spot: None,
            muffled: false,
            travels: false,
            line,
        });
        PlaySound {
            speaker: self.speaker,
            index,
        }
    }

    /// Start one of several recordings of the same thing, never the same one twice running from
    /// this line of code.
    ///
    /// # Panics
    /// The list is empty.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const STEPS: [SoundAsset; 2] = [SoundAsset::new("sounds/step_1"), SoundAsset::new("sounds/step_2")];
    /// fn step(mut audio: Audio) { audio.play_any(&STEPS).volume(0.4); }
    /// ```
    #[track_caller]
    pub fn play_any(&mut self, takes: &[SoundAsset]) -> PlaySound<'_> {
        assert!(!takes.is_empty(), "play_any was given no sounds");
        let take = self
            .speaker
            .borrow_mut()
            .next_take(Location::caller(), takes.len());
        self.play(takes[take])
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
        change(&mut self.speaker.borrow_mut().queued[self.index].sound);
        self
    }

    /// Play the sound at a place in the world, so it falls off with distance and pans by side.
    /// In a 3D scene it also loses treble as it gets farther away, and is muffled while the
    /// level stands between it and the camera.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const HIT: SoundAsset = SoundAsset::new("sounds/hit");
    /// fn flat(mut audio: Audio) { audio.play(HIT).at(vec2(3, 0)); }
    /// fn deep(mut audio: Audio) { audio.play(HIT).at(vec3(3, 1, -8)); audio.play(HIT).at([3.0, 1.0, -8.0]); }
    /// fn muzzle(mut audio: Audio, gun: Entity) { audio.play(HIT).at(Spot3d::on(gun, [0.0, 0.0, -0.4])); }
    /// ```
    pub fn at(self, place: impl Into<SoundSpot>) -> Self {
        let (at, at3d, spot) = match place.into().0 {
            Spot::Flat(at) => (Some(at), None, None),
            Spot::Deep(at) => (None, Some(at), None),
            Spot::On(spot) => (None, None, Some(spot)),
        };
        self.speaker.borrow_mut().queued[self.index].spot = spot;
        self.edit(|play| (play.at, play.at3d) = (at, at3d))
    }

    /// How much of the sound something solid takes, from 0 for none to 1 for a wall, in place of
    /// what the level of a 3D scene says. Use it for a door, a crate or anything else the level
    /// does not know, and `0.0` for a sound that nothing should muffle.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn behind_the_door(mut audio: Audio, at: Vec3) {
    ///     audio.play(SoundAsset::new("sounds/argue")).at(at).muffled(0.7);
    /// }
    /// ```
    pub fn muffled(self, muffle: f32) -> Self {
        self.speaker.borrow_mut().queued[self.index].muffled = true;
        self.edit(|play| play.muffle = share(muffle))
    }

    /// Let the sound take its time to arrive, as thunder does: 343 metres take a second. At most
    /// 128 are on their way at once, and they end with their scene. One played at more than twice
    /// its radius is out of range at once.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// fn thunder(mut audio: Audio, strike: Vec3) {
    ///     audio.play(SoundAsset::new("sounds/thunder")).at(strike).radius(4000.0).travels();
    /// }
    /// ```
    pub fn travels(self) -> Self {
        self.speaker.borrow_mut().queued[self.index].travels = true;
        self
    }

    /// How far the sound carries from its place, in world units. `f32::INFINITY` keeps its level
    /// at any distance.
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
    /// and one asked for once a voice has ended plays. A limit of 0 drops every play.
    ///
    /// ```
    /// fn hit(mut audio: thrum::Audio) { audio.play(thrum::SoundAsset::new("sounds/hit")).limit(4); }
    /// ```
    pub fn limit(self, voices: u16) {
        self.speaker.borrow_mut().queued[self.index].sound.limit = Some(voices);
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

    /// How much of the sound something solid takes on this screen, from 0 for none to 1 for a
    /// wall, in place of what the level of a 3D scene says.
    ///
    /// ```
    /// fn door(sound: &mut thrum::ShownSound, open: bool) { sound.muffled(if open { 0.0 } else { 0.7 }); }
    /// ```
    pub fn muffled(&mut self, muffle: f32) -> &mut Self {
        self.speaker
            .borrow_mut()
            .shown
            .entry(self.entity)
            .or_default()
            .muffle = Some(share(muffle));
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
    /// Its place in a 2D scene, or `None` for a sound heard as it is.
    ///
    /// ```
    /// fn read(value: &thrum::PlayedSound) -> Option<thrum::Vec2> { value.at }
    /// ```
    pub at: Option<Vec2>,
    /// Its place in a 3D scene, or `None` for a sound heard as it is.
    ///
    /// ```
    /// fn read(value: &thrum::PlayedSound) -> Option<thrum::Vec3> { value.at3d }
    /// ```
    pub at3d: Option<Vec3>,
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
    /// How much of it something solid takes, from 0 for none to 1 for a wall.
    ///
    /// ```
    /// fn behind_a_wall(value: &thrum::PlayedSound) -> bool { value.muffle > 0.5 }
    /// ```
    pub muffle: f32,
}

impl PlayedSound {
    fn place(&self) -> Option<[f32; 3]> {
        let deep = self
            .at3d
            .map(|at| [at.x.float(), at.y.float(), at.z.float()]);
        deep.or_else(|| self.at.map(|at| [at.x.float(), at.y.float(), 0.0]))
    }
}

/// A play as a frame function said it.
#[derive(Clone, Copy)]
struct Queued {
    sound: PlayedSound,
    /// Where it is to sound, until the picture that says it knows the place.
    spot: Option<Spot3d>,
    /// It says its own muffle.
    muffled: bool,
    travels: bool,
    line: Line,
}

/// What said a play.
#[derive(Clone, Copy)]
pub(crate) struct Line {
    /// The frame function.
    function: &'static str,
    at: &'static Location<'static>,
    /// The thing nearest to where it was played, for the tools.
    #[cfg(feature = "sound")]
    by: Option<Entity>,
}

impl std::fmt::Display for Line {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = self.function.rsplit("::").next().unwrap_or_default();
        if !name.is_empty() && !name.contains('{') {
            write!(out, "{name}, ")?;
        }
        write!(out, "{}:{}", self.at.file(), self.at.line())
    }
}

fn share(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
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
    /// Where it is heard from in a 2D scene, or `None` when it is heard everywhere.
    ///
    /// ```
    /// fn read(value: &thrum::SoundingEntity) -> Option<thrum::Vec2> { value.at }
    /// ```
    pub at: Option<Vec2>,
    /// Where it is heard from in a 3D scene, or `None` when it is heard everywhere.
    ///
    /// ```
    /// fn read(value: &thrum::SoundingEntity) -> Option<thrum::Vec3> { value.at3d }
    /// ```
    pub at3d: Option<Vec3>,
    /// How much of it something solid takes, from 0 for none to 1 for a wall.
    ///
    /// ```
    /// fn behind_a_wall(value: &thrum::SoundingEntity) -> bool { value.muffle > 0.5 }
    /// ```
    pub muffle: f32,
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
    muffle: Option<f32>,
}

/// What the world gives one sounding entity this picture.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct EntityVoice {
    pub(crate) sound: SoundAsset,
    pub(crate) volume: f32,
    pub(crate) pitch: f32,
    pub(crate) place: Option<([f32; 3], f32)>,
    pub(crate) muffle: f32,
    pub(crate) held: bool,
}

/// What a picture's sounds are heard with.
#[derive(Clone, Copy)]
pub(crate) struct Surroundings<'a> {
    pub(crate) place: Place<'a>,
    #[cfg_attr(
        all(feature = "play", not(feature = "sound")),
        expect(dead_code, reason = "only a sound output sets its volumes")
    )]
    pub(crate) volumes: [f32; 3],
    /// The screen's clock, and how far it came since the last picture.
    pub(crate) seconds: f64,
    pub(crate) dt: f32,
    /// A window or page shows the game, so its sound has somewhere to go.
    pub(crate) hosted: bool,
}

/// What one picture says should be heard.
#[cfg(feature = "sound")]
pub(crate) struct Said<'a> {
    pub(crate) plays: &'a [(u64, PlayedSound, Line)],
    pub(crate) entities: &'a BTreeMap<Entity, EntityVoice>,
    pub(crate) music: (MusicAsset, [f32; 4], f32),
    pub(crate) ear: Ear,
    pub(crate) echo: Option<acoustics::Echo>,
    pub(crate) volumes: [f32; 3],
    pub(crate) seconds: f64,
    pub(crate) tick: u64,
}

/// One screen's sound: what frame functions said this picture and what was heard before.
#[derive(Default)]
pub(crate) struct Speaker {
    queued: Vec<Queued>,
    shown: HashMap<Entity, ShownSettings>,
    said: Vec<(u64, PlayedSound, Line)>,
    /// The frame function that is running.
    pub(crate) speaking: &'static str,
    /// The plays not yet read, without those that turned out not to be heard.
    played: Vec<(u64, PlayedSound)>,
    unheard: Vec<UnheardSound>,
    /// The plays the mix has not answered.
    #[cfg(feature = "sound")]
    unanswered: BTreeMap<u64, SoundAsset>,
    pub(crate) tally: unheard::Tally,
    /// Lines about sounds that did not play, for the screen to say.
    notices: Vec<String>,
    /// Sounds on their way, with the screen's second they arrive in.
    travelling: Vec<(f64, Queued)>,
    takes: HashMap<Location<'static>, usize>,
    walls: acoustics::Walls,
    entities: BTreeMap<Entity, EntityVoice>,
    /// The entities' places are in a 3D scene.
    deep: bool,
    /// The picture is of a tick that a tool stepped in a game it holds, whose sounds go on for it.
    pub(crate) stepped: bool,
    music: Option<PlayingMusic>,
    seed: u64,
    next_event: u64,
    #[cfg(feature = "sound")]
    pub(crate) output: Option<output::Output>,
    /// Who hears this screen, for an output that a later change of the game brings.
    #[cfg(all(
        feature = "sound",
        feature = "play",
        any(target_os = "macos", target_os = "ios")
    ))]
    pub(crate) hearer: output::Hearer,
}

impl Speaker {
    /// The entities whose sound a frame function changed in this picture.
    pub(crate) fn dressed(&self) -> impl Iterator<Item = Entity> + '_ {
        self.shown.keys().copied()
    }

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

    #[cfg(feature = "multiplayer")]
    pub(crate) fn renumber(
        &mut self,
        renumbered: &crate::game::multiplayer::prediction::births::Renumbered,
    ) {
        self.walls.renumber(renumbered);
        #[cfg(feature = "sound")]
        if let Some(output) = &mut self.output {
            output.renumber(renumbered);
        }
    }

    /// Start a picture: what was shown for the last one is forgotten.
    pub(crate) fn begin(&mut self) {
        self.queued.clear();
        self.shown.clear();
    }

    /// One of `count` takes for a line of code, and not the one it gave last.
    fn next_take(&mut self, line: &'static Location<'static>, count: usize) -> usize {
        let last = self.takes.get(line).copied().filter(|&last| last < count);
        let choices = count - usize::from(last.is_some() && count > 1);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_precision_loss,
            clippy::cast_sign_loss,
            reason = "a fraction of a short list"
        )]
        let mut take = ((self.next_fraction() * choices as f32) as usize).min(choices - 1);
        if count > 1 && last.is_some_and(|last| take >= last) {
            take += 1;
        }
        self.takes.insert(*line, take);
        take
    }

    /// How many sounds the frame functions of this picture have played so far.
    #[cfg(feature = "sound")]
    pub(crate) const fn plays(&self) -> usize {
        self.queued.len()
    }

    /// Whether what a player would have heard is kept, for somebody to listen to.
    #[cfg(feature = "sound")]
    pub(crate) fn is_kept(&mut self) -> bool {
        self.output.as_mut().is_some_and(output::Output::keeps)
    }

    /// What a player would have heard in the last seconds, if it is kept.
    #[cfg(feature = "sound")]
    pub(crate) fn listen(
        &mut self,
        seconds: f64,
    ) -> Option<(Vec<[f32; 2]>, thrum_hearing::Report)> {
        let coming = self
            .travelling
            .iter()
            .map(|(_, own)| (&own.sound, &own.line));
        self.output.as_mut()?.listen(seconds, coming)
    }

    /// Take over the mix of the game this one replaces, and what it said and counted.
    #[cfg(all(
        feature = "sound",
        feature = "play",
        feature = "dev",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn carry_on(&mut self, from: &mut Self) {
        self.output = from.output.take();
        #[cfg(not(target_arch = "wasm32"))]
        self.hearer.clone_from(&from.hearer);
        self.unanswered = std::mem::take(&mut from.unanswered);
        self.tally = std::mem::take(&mut from.tally);
        self.next_event = from.next_event;
        self.seed = from.seed;
    }

    /// The scene ended, or the game went back: what was on its way does not arrive.
    pub(crate) fn drop_travelling(&mut self) {
        self.travelling.clear();
    }

    /// The sounds started since the last read.
    pub(crate) fn take_played(&mut self) -> Vec<PlayedSound> {
        self.settle();
        let played = std::mem::take(&mut self.played);
        played.into_iter().map(|(_, play)| play).collect()
    }

    #[cfg(all(
        feature = "dev",
        feature = "ui",
        any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
    ))]
    pub(crate) fn played(&self) -> impl Iterator<Item = &PlayedSound> {
        self.played.iter().map(|(_, play)| play)
    }

    /// The sounds that did not play since the last read.
    pub(crate) fn take_unheard(&mut self) -> Vec<UnheardSound> {
        self.settle();
        std::mem::take(&mut self.unheard)
    }

    /// The lines to say about sounds that did not play, each once.
    pub(crate) fn take_notices(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notices)
    }

    /// A play that never reached the mix.
    fn missed(&mut self, play: &Queued, why: Unheard) {
        #[cfg(feature = "sound")]
        if let Some(output) = &mut self.output {
            output.miss(&play.sound, &play.line, why);
        }
        self.not_heard(play.sound.sound, why);
    }

    fn not_heard(&mut self, sound: SoundAsset, why: Unheard) {
        self.say(sound, |tally, name| tally.unheard(sound, why, name));
        self.unheard.push(UnheardSound { sound, why });
    }

    /// Says a line about a sound, if the tally has one, with the sound's name.
    fn say(
        &mut self,
        sound: SoundAsset,
        line: impl FnOnce(&mut unheard::Tally, &dyn Fn() -> String) -> Option<String>,
    ) {
        #[cfg(feature = "sound")]
        let known = self
            .output
            .as_ref()
            .and_then(|output| output.name(sound.id));
        #[cfg(not(feature = "sound"))]
        let known: Option<&str> = None;
        // A sound read back from the world has only its identity.
        let name = || known.map_or_else(|| format!("{sound:?}"), str::to_owned);
        self.notices.extend(line(&mut self.tally, &name));
    }

    /// Hear from the mix which plays started, and take back the ones that did not.
    #[cfg_attr(
        not(feature = "sound"),
        expect(clippy::unused_self, reason = "there is no mix to hear from")
    )]
    pub(crate) fn settle(&mut self) {
        #[cfg(feature = "sound")]
        {
            let Some(output) = &mut self.output else {
                return;
            };
            for (event, why) in output.answers() {
                let Some(sound) = self.unanswered.remove(&event) else {
                    continue;
                };
                if let Some(why) = why {
                    self.played.retain(|&(played, _)| played != event);
                    self.not_heard(sound, why);
                } else {
                    self.tally.started += 1;
                }
            }
            if let Some(output) = &mut self.output {
                self.notices.append(&mut output.notices);
            }
        }
    }

    pub(crate) fn sounding(&self) -> Vec<SoundingEntity> {
        self.entities
            .iter()
            .map(|(&entity, voice)| SoundingEntity {
                entity,
                sound: voice.sound,
                at: voice
                    .place
                    .filter(|_| !self.deep)
                    .map(|([x, y, _], _)| Vec2 {
                        x: Num::from(x),
                        y: Num::from(y),
                    }),
                at3d: voice
                    .place
                    .filter(|_| self.deep)
                    .map(|([x, y, z], _)| crate::vec3(x, y, z)),
                muffle: voice.muffle,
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

    /// Let no wall of the level muffle the loops of these entities in this picture.
    pub(crate) fn in_hand(&mut self, entities: impl Iterator<Item = Entity>) {
        for entity in entities {
            self.shown
                .entry(entity)
                .or_default()
                .muffle
                .get_or_insert(0.0);
        }
    }

    /// Find the places of the sounds that this picture says on a [`Spot3d`]. `find` gives one and
    /// whether the player holds it: no wall is nearer than the hand.
    pub(crate) fn find_spots(&mut self, find: &dyn Fn(Spot3d) -> Option<([f32; 3], bool)>) {
        let mut queued = std::mem::take(&mut self.queued);
        queued.retain_mut(|play| {
            let Some(spot) = play.spot.take() else {
                return true;
            };
            let Some(([x, y, z], held)) = find(spot) else {
                self.missed(play, Unheard::Nowhere);
                return false;
            };
            play.sound.at3d = Some(crate::vec3(x, y, z));
            play.muffled |= held;
            true
        });
        self.queued = queued;
    }

    /// End a picture: gather what frame functions said and hand it to the output. `place` says where
    /// the picture has an entity, for a sound to be heard there.
    pub(crate) fn finish(
        &mut self,
        world: &crate::runtime::State,
        page: &thrum_core::sim::PublicationPage,
        place: &dyn Fn(thrum_core::Handle, Entity) -> Option<[f32; 3]>,
        music: &Music,
        around: Surroundings<'_>,
    ) {
        self.settle();
        self.deep = around.place.level.is_some();
        self.walls.begin();
        self.gather_entities(world, page, place);
        let shown = &self.shown;
        self.walls
            .loops(around.place, around.dt, &mut self.entities, |entity| {
                shown.get(&entity).is_some_and(|over| over.muffle.is_some())
            });
        let mut said = std::mem::take(&mut self.said);
        said.clear();
        #[cfg(feature = "sound")]
        self.find_nearest(page, place);
        self.gather_plays(around, &mut said);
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
            self.unanswered
                .extend(said.iter().map(|&(event, play, _)| (event, play.sound)));
            output.picture(&Said {
                plays: &said,
                entities: &self.entities,
                music: (music.track, gains, music.fade),
                ear: around.place.ear,
                echo: around
                    .place
                    .level
                    .and_then(|(_, acoustics)| acoustics.gives_back()),
                volumes: around.volumes,
                seconds: around.seconds,
                tick: page.id().tick,
            });
        }
        self.said = said;
        self.settle();
        if around.hosted {
            // Nobody reads a running game's sounds but a recorder, which reads every picture.
            self.played.drain(..self.played.len().saturating_sub(KEPT));
            self.unheard
                .drain(..self.unheard.len().saturating_sub(KEPT));
        }
        #[cfg(feature = "sound")]
        while self.unanswered.len() > KEPT {
            self.unanswered.pop_first();
        }
    }

    /// The voice of each sounding entity.
    fn gather_entities(
        &mut self,
        world: &crate::runtime::State,
        page: &thrum_core::sim::PublicationPage,
        place: &dyn Fn(thrum_core::Handle, Entity) -> Option<[f32; 3]>,
    ) {
        use crate::data::Stored;
        let held = crate::runtime::State::paused(world) && !self.stepped;
        let shown = &self.shown;
        let mut entities = BTreeMap::new();
        let mut hear = |handle, id: thrum_core::StableId, sound: Option<&Stored<Sound>>, stands| {
            let Some(sound) = sound.map(|sound| &sound.0) else {
                return;
            };
            let entity = Entity(id.0);
            if world.tree.is_disabled(entity) {
                return;
            }
            let over = shown.get(&entity).copied().unwrap_or_default();
            let at = (sound.placed && stands).then(|| place(handle, entity));
            let place = at.flatten().map(|at| {
                let radius = sound.radius.map_or(HEARD_WITHIN, Num::float);
                let endless = radius >= f32::MAX;
                (at, if endless { f32::INFINITY } else { radius })
            });
            entities.insert(
                entity,
                EntityVoice {
                    sound: sound.asset,
                    volume: over.volume.unwrap_or(sound.volume.float()),
                    pitch: over.pitch.unwrap_or(sound.pitch.float()),
                    place,
                    muffle: over.muffle.unwrap_or(0.0),
                    held,
                },
            );
        };
        if self.deep {
            page.visit2::<Stored<Sound>, Stored<crate::Transform3d>>(|handle, id, sound, at| {
                hear(handle, id, sound, at.is_some());
            });
        } else {
            page.visit2::<Stored<Sound>, Stored<crate::Transform2d>>(|handle, id, sound, at| {
                hear(handle, id, sound, at.is_some());
            });
        }
        self.entities = entities;
    }

    /// Say what stands nearest to each play at a place, for a mix that is kept.
    #[cfg(feature = "sound")]
    fn find_nearest(
        &mut self,
        page: &thrum_core::sim::PublicationPage,
        place: &dyn Fn(thrum_core::Handle, Entity) -> Option<[f32; 3]>,
    ) {
        use crate::data::Stored;
        let keeps = self.output.as_mut().is_some_and(output::Output::keeps);
        if !keeps || self.queued.iter().all(|play| play.sound.place().is_none()) {
            return;
        }
        let mut nearest = vec![f32::INFINITY; self.queued.len()];
        let queued = &mut self.queued;
        let mut look = |handle, id: thrum_core::StableId, stands: bool| {
            let entity = Entity(id.0);
            let Some(at) = stands.then(|| place(handle, entity)).flatten() else {
                return;
            };
            for (play, nearest) in queued.iter_mut().zip(&mut nearest) {
                let Some(played) = play.sound.place() else {
                    continue;
                };
                let away: f32 = (0..3).map(|axis| (played[axis] - at[axis]).powi(2)).sum();
                if away < *nearest {
                    *nearest = away;
                    // Farther than a stride it is not by the thing.
                    play.line.by = (away < 2.25).then_some(entity);
                }
            }
        };
        if self.deep {
            page.visit2::<Stored<crate::Transform3d>, Stored<crate::Transform3d>>(
                |handle, id, at, _| look(handle, id, at.is_some()),
            );
        } else {
            page.visit2::<Stored<crate::Transform2d>, Stored<crate::Transform2d>>(
                |handle, id, at, _| look(handle, id, at.is_some()),
            );
        }
    }

    /// The plays that start in this picture, numbered: those said in it and those that arrive.
    fn gather_plays(&mut self, around: Surroundings<'_>, said: &mut Vec<(u64, PlayedSound, Line)>) {
        let now = around.seconds;
        let mut starting = Vec::new();
        self.travelling.retain(|&(due, play)| {
            let arrived = due <= now;
            if arrived {
                starting.push((due, play));
            }
            !arrived
        });
        starting.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut starting: Vec<_> = starting.into_iter().map(|(_, play)| play).collect();
        for play in std::mem::take(&mut self.queued) {
            if play.sound.at.is_some() && around.place.level.is_some() {
                self.say(play.sound.sound, |tally, name| tally.flat(name));
            }
            let place = play.sound.place().filter(|_| play.travels);
            let away = place.map_or(0.0, |place| around.place.ear.distance(place));
            // Past twice its radius only a listener half as fast as sound could meet it, so it is
            // judged now and keeps no place.
            let waits = away > 0.0 && away < 2.0 * f64::from(play.sound.radius);
            if !waits {
                starting.push(play);
            } else if self.travelling.len() == TRAVELLING {
                self.missed(&play, Unheard::TooMany);
            } else {
                self.travelling.push((now + away / SPEED, play));
            }
        }
        for queued in starting {
            let Queued {
                sound: mut play,
                muffled,
                line,
                ..
            } = queued;
            let place = play.place();
            // The mix judges a play against this same listener, but only when it next pulls. A
            // place that is no number is within reach of nothing.
            let radius = f64::from(play.radius);
            if !place.is_none_or(|place| around.place.ear.distance(place) < radius) {
                self.missed(&queued, Unheard::OutOfRange);
                continue;
            }
            if play.limit == Some(0) {
                self.missed(&queued, Unheard::TooMany);
                continue;
            }
            #[cfg(feature = "sound")]
            if around.hosted && self.output.is_none() {
                self.missed(&queued, Unheard::NoDevice);
                continue;
            }
            if let Some(place) = place
                && !muffled
            {
                play.muffle = self.walls.play(around.place, place);
            }
            self.next_event += 1;
            said.push((self.next_event, play, line));
            self.played.push((self.next_event, play));
        }
    }
}
