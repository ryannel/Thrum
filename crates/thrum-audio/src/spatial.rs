use crate::{Listener, Place, VoiceSettings};

/// Default forward direction perpendicular to [Listener::default]'s right vector.
pub const DEFAULT_FORWARD: [f32; 3] = [0.0, 0.0, -1.0];

/// Maximum interaural time difference in mix frames (0.5 ms at 48 kHz).
pub const MAX_ITD_FRAMES: usize = 24;
/// Outer-ear reflection strength relative to the direct tap.
pub const PINNA_ALPHA: f32 = 0.35;
/// Outer-ear reflection lag for a source dead ahead (8 kHz notch at 48 kHz).
pub const PINNA_FRONT_LAG: usize = 3;
/// Outer-ear reflection lag at coincidence or pure lateral bearing (6 kHz notch).
pub const PINNA_CENTER_LAG: usize = 4;
/// Outer-ear reflection lag for a source dead behind (4.8 kHz notch at 48 kHz).
pub const PINNA_REAR_LAG: usize = 5;
/// Number of active FIR taps per ear in the short-HRTF model.
pub const HEADPHONE_TAPS_PER_EAR: usize = 4;
/// Fixed sample history length per emitter slot (power of two >= MAX_ITD + PINNA_REAR + 1).
pub const HEADPHONE_HISTORY_FRAMES: usize = 32;

/// Requested or active spatial output mode for placed emitters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SpatialMode {
    /// Ordinary stereo equal-power panning.
    #[default]
    Stereo,
    /// Short-HRTF headphone spatialisation using listener right and forward.
    Headphones,
}

/// Reason an output owner declares headphone support unavailable at setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadphoneUnavailable {
    /// Output is not known to be headphones (for example speakers or an unconfirmed route).
    NotHeadphones,
    /// Platform or output does not support headphone spatialisation.
    UnsupportedOutput,
}

/// Headphone support declared by the output owner at setup.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeadphoneSupport {
    /// Headphone spatialisation is available.
    #[default]
    Available,
    /// Headphone spatialisation is unavailable for the named reason.
    Unavailable(HeadphoneUnavailable),
}

/// Why a headphone spatialisation request fell back to ordinary stereo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeadphoneFallback {
    /// The output owner declared headphone support unavailable at setup.
    Unavailable(HeadphoneUnavailable),
    /// Spatial headphone processing was not enabled in the mix configuration.
    Disabled,
}

/// Optional headphone spatialisation and Doppler motion settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialConfig {
    /// Initial requested spatial output mode.
    pub mode: SpatialMode,
    /// Headphone support declared by the output owner at setup.
    pub headphones: HeadphoneSupport,
    /// Speed of sound in game units per second for Doppler, or None to disable Doppler.
    pub sound_speed: Option<f32>,
}

impl Default for SpatialConfig {
    fn default() -> Self {
        Self {
            mode: SpatialMode::Stereo,
            headphones: HeadphoneSupport::Available,
            sound_speed: Some(343.0),
        }
    }
}

impl SpatialConfig {
    pub(crate) fn valid(self) -> bool {
        self.sound_speed
            .is_none_or(|speed| speed.is_finite() && speed > 0.0)
    }

    pub(crate) fn resolve(
        self,
        requested: SpatialMode,
    ) -> (SpatialMode, Option<HeadphoneFallback>) {
        match requested {
            SpatialMode::Stereo => (SpatialMode::Stereo, None),
            SpatialMode::Headphones => match self.headphones {
                HeadphoneSupport::Available => (SpatialMode::Headphones, None),
                HeadphoneSupport::Unavailable(reason) => (
                    SpatialMode::Stereo,
                    Some(HeadphoneFallback::Unavailable(reason)),
                ),
            },
        }
    }
}

/// One ear's four-tap FIR filter in the short-HRTF model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct EarTaps {
    pub(crate) lags: [usize; HEADPHONE_TAPS_PER_EAR],
    pub(crate) weights: [f32; HEADPHONE_TAPS_PER_EAR],
}

/// Left and right ear responses for a placed source in the listener's frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HeadphoneResponse {
    pub(crate) left: EarTaps,
    pub(crate) right: EarTaps,
}

impl Default for HeadphoneResponse {
    fn default() -> Self {
        let center = ear_taps(0.0, PINNA_CENTER_LAG);
        Self {
            left: center,
            right: center,
        }
    }
}

fn ear_taps(shadow: f64, pinna_lag: usize) -> EarTaps {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "shadow is in 0..=1 so ITD is in 0..=MAX_ITD_FRAMES"
    )]
    let itd = (shadow * MAX_ITD_FRAMES as f64).round() as usize;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "ear gain and head-shadow weight are bounded in 0..=1"
    )]
    let (ear_gain, b) = ((1.0 - 0.4 * shadow) as f32, (0.45 * shadow) as f32);
    let w_dir = 1.0 / (1.0 + PINNA_ALPHA);
    let w_pin = PINNA_ALPHA / (1.0 + PINNA_ALPHA);
    EarTaps {
        lags: [itd, itd + 1, itd + pinna_lag, itd + pinna_lag + 1],
        weights: [
            ear_gain * (1.0 - b) * w_dir,
            ear_gain * b * w_dir,
            ear_gain * (1.0 - b) * w_pin,
            ear_gain * b * w_pin,
        ],
    }
}

pub(crate) fn headphone_response(
    place: Place,
    listener: Listener,
    forward: [f32; 3],
) -> HeadphoneResponse {
    let (offset, distance_squared) = offsets(place, listener);
    let distance = distance_squared.sqrt();
    let (lat, fb) = if distance == 0.0 {
        (0.0, 0.0)
    } else {
        let scale = (distance / f64::from(listener.near)).min(1.0);
        let lat = (dot(offset, listener.right.map(f64::from)) / distance * scale).clamp(-1.0, 1.0);
        let fb = (dot(offset, forward.map(f64::from)) / distance * scale).clamp(-1.0, 1.0);
        (lat, fb)
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "fb is in -1..=1 so pinna lag is in 3..=5"
    )]
    let pinna_lag = (PINNA_CENTER_LAG as f64 - fb).round() as usize;
    HeadphoneResponse {
        left: ear_taps(lat.max(0.0), pinna_lag),
        right: ear_taps((-lat).max(0.0), pinna_lag),
    }
}

pub(crate) fn normalize_forward(right: [f32; 3], forward: [f32; 3]) -> Option<[f32; 3]> {
    if !finite(forward) {
        return None;
    }
    let r = right.map(f64::from);
    let f = forward.map(f64::from);
    let proj = dot(f, r);
    let perp = std::array::from_fn(|i| f[i] - proj * r[i]);
    let length = dot(perp, perp).sqrt();
    if length <= 1e-6 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "normalized components fit in f32"
    )]
    Some(perp.map(|c| (c / length) as f32))
}

pub(crate) fn default_forward_for(right: [f32; 3], preferred: [f32; 3]) -> [f32; 3] {
    normalize_forward(right, preferred)
        .or_else(|| normalize_forward(right, DEFAULT_FORWARD))
        .or_else(|| normalize_forward(right, [0.0, 1.0, 0.0]))
        .expect("unit right vector always has an orthogonal axis")
}

pub(crate) fn doppler_pitch(
    authored_pitch: f32,
    sound_speed: f32,
    dt: f32,
    prev_source: [f32; 3],
    curr_source: [f32; 3],
    prev_listener: [f32; 3],
    curr_listener: [f32; 3],
) -> f32 {
    let offset = std::array::from_fn(|i| f64::from(curr_source[i]) - f64::from(curr_listener[i]));
    let distance = dot(offset, offset).sqrt();
    if distance == 0.0 {
        return authored_pitch;
    }
    let rel = std::array::from_fn(|i| {
        (f64::from(curr_source[i]) - f64::from(prev_source[i]))
            - (f64::from(curr_listener[i]) - f64::from(prev_listener[i]))
    });
    let radial_speed = dot(rel, offset) / (distance * f64::from(dt));
    let c = f64::from(sound_speed);
    if radial_speed <= -c {
        return 2.0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped pitch ratio is within 0.5 to 2.0"
    )]
    let shifted = (f64::from(authored_pitch) * c / (c + radial_speed)).clamp(0.5, 2.0) as f32;
    shifted
}

pub(crate) fn distance_gain(settings: VoiceSettings, listener: Listener) -> f32 {
    loudness(settings, listener).unwrap_or(0.0)
}

pub(crate) fn place_valid(place: Option<Place>) -> bool {
    place_finite(place) && place.is_none_or(|p| p.radius > 0.0)
}

pub(crate) fn place_finite(place: Option<Place>) -> bool {
    place.is_none_or(|p| (p.radius.is_finite() || p.radius == f32::INFINITY) && finite(p.position))
}

pub(crate) fn settings_valid(settings: VoiceSettings) -> bool {
    settings_finite(settings) && settings.place.is_none_or(|p| p.radius > 0.0)
}

pub(crate) fn settings_finite(settings: VoiceSettings) -> bool {
    settings.volume.is_finite()
        && settings.pitch.is_finite()
        && settings.muffle.is_finite()
        && place_finite(settings.place)
}

pub(crate) fn listener_finite(listener: Listener) -> bool {
    finite(listener.position)
        && finite(listener.right)
        && listener.near.is_finite()
        && listener.air.is_finite()
}

pub(crate) fn normalized(mut listener: Listener) -> Option<Listener> {
    if !listener_finite(listener) || listener.near <= 0.0 || listener.air < 0.0 {
        return None;
    }
    let right = listener.right.map(f64::from);
    let length = dot(right, right).sqrt();
    if length == 0.0 {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "normalized components fit in f32"
    )]
    {
        listener.right = right.map(|component| (component / length) as f32);
    }
    Some(listener)
}

fn finite(value: [f32; 3]) -> bool {
    value.into_iter().all(f32::is_finite)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn offsets(place: Place, listener: Listener) -> ([f64; 3], f64) {
    let offset =
        std::array::from_fn(|i| f64::from(place.position[i]) - f64::from(listener.position[i]));
    (offset, dot(offset, offset))
}

fn attenuation(distance: f64, radius: f32) -> f32 {
    let remaining = 1.0 - distance / f64::from(radius);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "linear gain is within 0 to 1"
    )]
    let gain = (remaining * remaining) as f32;
    gain
}

pub(crate) fn loudness(settings: VoiceSettings, listener: Listener) -> Option<f32> {
    let volume = heard_volume(settings);
    let Some(place) = settings.place else {
        return Some(volume);
    };
    let (_, distance_squared) = offsets(place, listener);
    let distance = distance_squared.sqrt();
    (distance < f64::from(place.radius)).then(|| volume * attenuation(distance, place.radius))
}

pub(crate) fn gains(settings: VoiceSettings, listener: Listener) -> [f32; 2] {
    let volume = heard_volume(settings);
    let Some(place) = settings.place else {
        return [volume; 2];
    };
    let (offset, distance_squared) = offsets(place, listener);
    let distance = distance_squared.sqrt();
    if distance >= f64::from(place.radius) {
        return [0.0; 2];
    }
    let near = f64::from(listener.near);
    let pan = (dot(offset, listener.right.map(f64::from))
        / (distance_squared + near * near).sqrt())
    .clamp(-1.0, 1.0);
    let gain = volume * attenuation(distance, place.radius);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "pan scales are within 0 to sqrt(2)"
    )]
    let pan_gains = [(1.0 - pan).sqrt() as f32, (1.0 + pan).sqrt() as f32];
    pan_gains.map(|scale| gain * scale)
}

/// What a voice gives the echo of its place, before the sample's own level. It falls as the square
/// root of what is heard directly, so a far sound is mostly echo. A sound with no place has none.
pub(crate) fn send(settings: VoiceSettings, listener: Listener) -> f32 {
    settings.place.map_or(0.0, |place| {
        let distance = offsets(place, listener).1.sqrt();
        let near = (1.0 - distance / f64::from(place.radius)).max(0.0);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "linear gain is within 0 to 1"
        )]
        let near = near as f32;
        heard_volume(settings) * near
    })
}

/// The corner of a placed sound's low-pass beside the listener, in hertz.
const OPEN_CORNER: f64 = 20_000.0;
/// The corner behind a wall, in hertz.
const WALL_CORNER: f64 = 800.0;
/// The share of the level a wall takes.
const WALL_LOSS: f32 = 0.78;

fn heard_volume(settings: VoiceSettings) -> f32 {
    settings.volume * (1.0 - WALL_LOSS * settings.muffle)
}

/// The share of the way to the next sample that a voice's one-pole low-pass goes in a frame.
/// One leaves the samples as they are, which is every voice with nothing to lose treble to.
pub(crate) fn tone(settings: VoiceSettings, listener: Listener) -> f32 {
    let far = settings.place.filter(|_| listener.air > 0.0).map(|place| {
        let air = f64::from(listener.air);
        air / (air + offsets(place, listener).1.sqrt())
    });
    if far.is_none() && settings.muffle == 0.0 {
        return 1.0;
    }
    let open = OPEN_CORNER * far.unwrap_or(1.0);
    let clear = 1.0 - f64::from(settings.muffle);
    let shut = open.min(WALL_CORNER);
    let corner = shut + (open - shut) * clear * clear;
    let turn = std::f64::consts::TAU * corner / f64::from(crate::SAMPLE_RATE);
    // One less e to the minus turn, by the first terms of its series. The exponential itself
    // is a library call, whose last bits differ between the Mac and WebAssembly.
    let series = 1.0 + turn * (1.0 + turn / 2.0 * (1.0 + turn / 3.0 * (1.0 + turn / 4.0)));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the share is between 0 and 1"
    )]
    let share = (1.0 - 1.0 / series) as f32;
    share
}

pub(crate) fn glide(current: f32, target: f32, step: f32) -> f32 {
    current + (target - current).clamp(-step, step)
}
