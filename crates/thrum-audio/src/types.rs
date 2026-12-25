use std::{error, fmt, num::NonZeroUsize};

/// Sizes and tuning chosen when the mix is created.
#[derive(Clone, Copy, Debug)]
pub struct Config {
    /// Whether the mix can give placed voices an [`Echo`](crate::Echo). It reserves about 0.7 MB,
    /// touched once an echo is set. Disabled by default.
    pub echo: bool,
    /// Optional headphone spatialisation and Doppler motion settings. Disabled by default.
    pub spatial: Option<crate::SpatialConfig>,
    /// Optional priority displacement and virtual-voice phase continuity. Disabled by default.
    pub crowd: Option<CrowdConfig>,
    /// Voice slots for sounds that happen.
    pub one_shots: usize,
    /// Voice slots for emitters.
    pub emitters: usize,
    /// In-flight commands.
    pub commands: usize,
    /// Most recent outcomes kept between reads.
    pub outcomes: usize,
    /// Capacity of each of the sound and music tables.
    pub sounds: usize,
    /// Most layers a track can register, from one to four. Defaults to four.
    pub music_layers: usize,
    /// Length of a fade in or out, in frames.
    pub ramp_frames: u32,
    /// Maximal change in a gliding gain or pitch per frame.
    pub glide_step: f32,
    /// Magnitude where the final soft clip starts.
    pub knee: f32,
    /// Fraction by which a challenger must exceed a voiced emitter.
    pub emitter_margin: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            echo: false,
            spatial: None,
            crowd: None,
            one_shots: 48,
            emitters: 16,
            commands: 256,
            outcomes: 512,
            sounds: 256,
            music_layers: thrum_audio_format::MAX_MUSIC_LAYERS,
            ramp_frames: 128,
            glide_step: 1.0 / 128.0,
            knee: 0.75,
            emitter_margin: 0.125,
        }
    }
}

/// Configuration for opt-in crowded-mix priority and virtual-voice phase continuity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrowdConfig {
    /// Default priority for ordinary effects and emitters.
    pub default_priority: i32,
    /// Default priority for speech plays when no explicit priority is supplied.
    pub speech_priority: i32,
}

impl Default for CrowdConfig {
    fn default() -> Self {
        Self {
            default_priority: 0,
            speech_priority: 10,
        }
    }
}

/// Outcome of offering one compressed stretch block to a progressive music track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockFeed {
    /// The stretch was validated and enqueued.
    Accepted,
    /// The bounded block queue is full; try again after the mix consumes a stretch.
    Full,
    /// The non-looping track has already received its final stretch.
    Complete,
}

/// Queue occupancy and next-range guidance for a progressive music track.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgressiveStatus {
    /// Configured maximum number of queued stretches.
    pub capacity: usize,
    /// Number of stretches currently queued.
    pub queued: usize,
    /// Maximum number of stretches ever queued at once.
    pub high_water: usize,
    /// Retained queue byte storage allocated for this track's blocks.
    pub retained_bytes: usize,
    /// Next byte range of the cooked product to supply, or None when non-looping and complete.
    pub next_range: Option<std::ops::Range<usize>>,
}

/// Why audio setup could not be completed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A configuration value or capacity is invalid.
    Config,
    /// The sample data contains no frame.
    EmptySound,
    /// The channel count is outside mono or stereo.
    Channels,
    /// Samples do not form complete frames, or there are too many frames.
    Frames,
    /// The sound table is full.
    SoundTableFull,
    /// The sound identity is not registered.
    UnknownSound,
    /// The proposed emitter settings are invalid.
    EmitterSettings,
    /// A mix from a different handle was supplied.
    ForeignMix,
    /// The music table is full.
    MusicTableFull,
    /// The requested track is not registered.
    UnknownMusic,
    /// The track was already registered complete.
    CompleteMusic,
    /// A cooked track exceeds the configured layer capacity.
    MusicLayerCapacity,
    /// A replacement must have the same names in the same order.
    MusicLayerNames,
    /// A music say must supply one finite gain per layer or none.
    MusicLayerGains,
    /// A music fade must be finite, nonnegative and fit in the frame counter.
    FadeTime,
    /// A progressive music track requires a positive bounded block-queue capacity.
    BlockCapacity,
    /// The track was not opened for progressive block streaming.
    NotProgressiveMusic,
    /// A cooked sound or music product failed validation.
    Product(thrum_audio_format::AudioProductError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Config => "invalid mix configuration",
            Self::EmptySound => "sound has no frames",
            Self::Channels => "sound must have one or two channels",
            Self::Frames => "sound must contain complete frames and fit in a 32-bit frame count",
            Self::SoundTableFull => "mix sound table is full",
            Self::UnknownSound => "sound identity is not registered",
            Self::EmitterSettings => "invalid emitter settings",
            Self::ForeignMix => "mix belongs to a different handle",
            Self::MusicTableFull => "mix music table is full",
            Self::UnknownMusic => "music identity is not registered",
            Self::CompleteMusic => "the music track was supplied complete",
            Self::MusicLayerCapacity => "cooked track exceeds the configured music layer capacity",
            Self::MusicLayerNames => "replacement has a different list of music layers",
            Self::MusicLayerGains => "expected one finite gain per music layer or none",
            Self::FadeTime => "music fade must be finite, nonnegative and fit in the frame counter",
            Self::BlockCapacity => "progressive music block capacity must be at least one",
            Self::NotProgressiveMusic => "music track was not opened for progressive streaming",
            Self::Product(error) => return error.fmt(f),
        })
    }
}

impl error::Error for Error {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::Product(error) => Some(error),
            _ => None,
        }
    }
}

impl From<thrum_audio_format::AudioProductError> for Error {
    fn from(error: thrum_audio_format::AudioProductError) -> Self {
        Self::Product(error)
    }
}

/// An identity returned by the music track table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MusicId(pub(crate) usize);

impl MusicId {
    pub(crate) fn index(self) -> usize {
        self.0
    }
}

/// An identity returned by the sound table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SoundId(pub(crate) u64);

/// An identity returned when an emitter is started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EmitterId(pub(crate) usize, pub(crate) u64);

/// The handle's number for one play call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PlayNumber(pub u64);

/// A sound's position and the distance at which it is silent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// Position in game units.
    pub position: [f32; 3],
    /// Audible radius in game units. An infinite radius is heard at full level from anywhere.
    pub radius: f32,
}

/// The mix's position and right direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listener {
    /// Position in game units.
    pub position: [f32; 3],
    /// Right direction, normalized when set.
    pub right: [f32; 3],
    /// Distance at which the pan softens.
    pub near: f32,
    /// Distance at which air has taken half the treble of a placed sound: the corner of its
    /// low-pass falls from 20 kHz beside the listener to 10 kHz here. Zero leaves the treble
    /// alone at every distance.
    pub air: f32,
}

impl Default for Listener {
    fn default() -> Self {
        Self {
            position: [0.0; 3],
            right: [1.0, 0.0, 0.0],
            near: 0.25,
            air: 0.0,
        }
    }
}

/// Linear mix gains.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volumes {
    /// Applied to the entire mix.
    pub master: f32,
    /// Applied to music streams.
    pub music: f32,
    /// Applied to sounds that happen and emitters.
    pub effects: f32,
}

impl Default for Volumes {
    fn default() -> Self {
        Self {
            master: 1.0,
            music: 1.0,
            effects: 1.0,
        }
    }
}

/// Desired settings for a voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceSettings {
    /// Linear gain in 0 to 1.
    pub volume: f32,
    /// Playback speed in 0.5 to 2.
    pub pitch: f32,
    /// Optional position and audible radius.
    pub place: Option<Place>,
    /// How far something solid stands between the sound and the listener, from 0 for a clear
    /// way to 1 for a wall. A muffled sound is quieter and loses its treble.
    pub muffle: f32,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            volume: 1.0,
            pitch: 1.0,
            place: None,
            muffle: 0.0,
        }
    }
}

/// A request to play a sound once.
#[derive(Clone, Copy, Debug)]
pub struct Play {
    /// Sound to play.
    pub sound: SoundId,
    /// Volume, pitch and optional place.
    pub settings: VoiceSettings,
    /// Maximum sounding one-shots of this sound, if specified.
    pub limit: Option<NonZeroUsize>,
    /// Opaque identity assigned by the caller.
    pub event: u64,
    /// Opaque simulation tick assigned by the caller, if any.
    pub tick: Option<u64>,
}

impl Play {
    /// A play at unit volume and pitch, with no limit or place.
    pub fn new(sound: SoundId, event: u64) -> Self {
        Self {
            sound,
            settings: VoiceSettings::default(),
            limit: None,
            event,
            tick: None,
        }
    }
}

/// The disposition of one play call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Fate {
    /// The first frame was mixed.
    Started,
    /// The sound's simultaneous voice limit was reached.
    Limit,
    /// The one-shot share of the pool had no quieter voice to replace.
    Pool,
    /// The sound's place was outside its audible radius.
    OutOfRange,
    /// The output was not pulling when the call was made.
    NothingPulling,
    /// An output epoch ended before this play started.
    Interrupted,
    /// There was no room in the command queue.
    QueueFull,
    /// A parameter was invalid or the sound had been removed.
    BadValue,
}

impl Fate {
    pub(crate) const ALL: [Self; 8] = [
        Self::Started,
        Self::Limit,
        Self::Pool,
        Self::OutOfRange,
        Self::NothingPulling,
        Self::Interrupted,
        Self::QueueFull,
        Self::BadValue,
    ];
}

/// What became of a play, matched by its play number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Unique number of the call.
    pub number: PlayNumber,
    /// Opaque event identity.
    pub event: u64,
    /// Opaque event tick.
    pub tick: Option<u64>,
    /// Output epoch when called.
    pub epoch: u64,
    /// What happened to the play.
    pub fate: Fate,
}

/// Mix counters and the latest published state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Record {
    /// Sounding voices, including releases until their ramps finish.
    pub voices: usize,
    /// Most voices sounding together in a rendered frame, including releases.
    pub peak_voices: usize,
    /// Live emitter count.
    pub emitters: usize,
    /// Emitters that a voice would make heard, at the last update: in range, and not at zero volume.
    pub eligible_emitters: usize,
    /// Selected emitters from the last update.
    pub voiced_emitters: usize,
    /// Voices displaced by a louder one-shot.
    pub displaced: u64,
    /// Sounding one-shots cut at an interruption.
    pub interrupted_voices: u64,
    /// Outcomes dropped because they exceeded the retained window.
    pub outcomes_lost: u64,
    /// Individual values clamped.
    pub clamped: u64,
    /// Invalid calls, including plays with bad values.
    pub bad_values: u64,
    /// Output frames with either sample at or above the clip knee.
    pub clipped_frames: u64,
    /// Maximum occupied command slots.
    pub queue_high_water: usize,
    /// Frames rendered while pulling.
    pub frames: u64,
    /// Current output epoch.
    pub epoch: u64,
    /// Whether a pull can render frames.
    pub pulling: bool,
    /// Music streams with active slots, including tracks fading out.
    pub music_streams: usize,
    /// Current music track, when one is fading in or plays steadily.
    pub current_track: Option<MusicId>,
    /// Next frame of the current track, with its loop applied.
    pub music_position: Option<u32>,
    /// Output frames in which one or more music streams lacked compressed data.
    pub music_underrun_frames: u64,
    /// Maximum occupied block slots across progressive music tracks.
    pub music_block_high_water: usize,
    pub(crate) fates: [u64; 8],
}

impl Record {
    /// Cumulative number of plays with this fate.
    pub fn plays(&self, fate: Fate) -> u64 {
        self.fates[fate as usize]
    }
}
