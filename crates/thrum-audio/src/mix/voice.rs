use crate::{
    Config, Listener, Outcome, Place, PlayNumber, SoundId, SpatialMode, VoiceSettings,
    samples::Lease, spatial,
};

pub(super) enum Route {
    Effects,
    Speech,
}

pub(super) struct Voice {
    pub(super) sound: SoundId,
    pub(super) pending: Option<Outcome>,
    pub(super) stop_after_start: bool,
    pub(super) number: Option<PlayNumber>,
    pub(super) emitter: Option<u64>,
    pub(super) route: Route,
    pub(super) priority: i32,
    samples: Lease,
    settings: VoiceSettings,
    position: f64,
    pitch: f32,
    gains: [f32; 2],
    targets: [f32; 2],
    // Each stereo output combines its dry channel with the downmix. Mono needs only gains.
    dry: [f32; 2],
    tone: Tone,
    envelope: Envelope,
    held: bool,
    outgoing: bool,
    released_sample: Option<f32>,
    released_stereo: Option<[f32; 2]>,
}

impl Voice {
    #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
    pub(super) fn web_source(&self) -> (f64, usize) {
        (self.position, self.samples.get().web_key())
    }

    #[cfg(all(target_arch = "wasm32", feature = "mix-module"))]
    pub(super) fn web_restore_position(&mut self, position: f64) {
        self.position = position % f64::from(self.samples.get().frames);
    }

    pub(super) fn new(
        sound: SoundId,
        samples: Lease,
        settings: VoiceSettings,
        listener: Listener,
        mode: SpatialMode,
        outcome: Option<Outcome>,
        emitter: Option<u64>,
        priority: i32,
        start_phase: Option<f64>,
    ) -> Self {
        let targets = target_gains(settings, listener, mode, emitter.is_some());
        let gains = if emitter.is_some() { [0.0; 2] } else { targets };
        let position = start_phase.map_or(0.0, |phase| {
            let length = f64::from(samples.get().frames);
            if length > 0.0 && phase.is_finite() && phase >= 0.0 {
                let mut wrapped = phase - (phase / length).floor() * length;
                if wrapped >= length {
                    wrapped -= length;
                }
                if wrapped < 0.0 {
                    wrapped = 0.0;
                }
                wrapped
            } else {
                0.0
            }
        });
        Self {
            sound,
            route: Route::Effects,
            priority,
            pending: outcome,
            stop_after_start: false,
            number: outcome.map(|play| play.number),
            emitter,
            samples,
            settings,
            position,
            pitch: settings.pitch,
            gains,
            targets,
            dry: if settings.place.is_none() {
                gains
            } else {
                [0.0; 2]
            },
            tone: Tone::new(spatial::tone(settings, listener)),
            envelope: Envelope::default(),
            held: false,
            outgoing: false,
            released_sample: None,
            released_stereo: None,
        }
    }

    pub(super) fn place(&self) -> Option<Place> {
        self.settings.place
    }

    pub(super) fn loudness(&self, listener: Listener) -> f32 {
        spatial::loudness(self.settings, listener).unwrap_or_default()
    }

    pub(super) fn retarget(&mut self, listener: Listener, mode: SpatialMode) {
        self.targets = target_gains(self.settings, listener, mode, self.emitter.is_some());
        self.tone.target = spatial::tone(self.settings, listener);
    }

    pub(super) fn set(
        &mut self,
        settings: VoiceSettings,
        listener: Listener,
        mode: SpatialMode,
        held: bool,
        ramp: u32,
    ) {
        self.settings = settings;
        self.retarget(listener, mode);
        if held != self.held {
            if !held && !self.audible() {
                // Apply changes made in silence before the release fades in at the saved phase.
                self.settle_settings();
                self.envelope.value = 0.0;
            }
            self.held = held;
            self.envelope.to(if held { 0.0 } else { 1.0 }, ramp);
        }
    }

    pub(super) fn settle(&mut self) {
        self.settle_settings();
        self.envelope.value = if self.held { 0.0 } else { 1.0 };
        self.envelope.remaining = 0;
    }

    fn settle_settings(&mut self) {
        self.gains = self.targets;
        self.tone.share = self.tone.target;
        self.dry = if self.settings.place.is_none() {
            self.gains
        } else {
            [0.0; 2]
        };
        self.pitch = self.settings.pitch;
    }

    pub(super) fn ramp_out(&mut self, config: Config, leaving_radius: bool) {
        let peak = self.gains[0].max(self.gains[1]) * self.envelope.value;
        let frames = if leaving_radius {
            range_ramp_frames(config, peak).expect("range ramp fits the validated configuration")
        } else {
            config.ramp_frames
        };
        self.outgoing = true;
        self.envelope.to(0.0, frames);
    }

    pub(super) fn audible(&self) -> bool {
        self.envelope.value != 0.0 && self.gains.iter().any(|&gain| gain > 0.0)
    }

    pub(super) fn sounding(&self) -> bool {
        !self.held || self.envelope.value != 0.0 || self.envelope.remaining != 0
    }

    #[expect(
        clippy::float_cmp,
        reason = "exact routing endpoints preserve the original sample arithmetic"
    )]
    pub(super) fn render(
        &mut self,
        config: Config,
        sums: &mut crate::buses::Sums,
        room: Option<(&mut super::rooms::Rooms, usize)>,
        headphones: Option<(&mut super::headphones::Headphones, usize)>,
    ) -> bool {
        let frame = if matches!(self.route, Route::Speech) {
            sums.speaking |= self.audible();
            &mut sums.speech
        } else {
            &mut sums.effects
        };
        let clip = self.samples.get();
        if self.envelope.value != 0.0 {
            let repeated = self.emitter.is_some();
            let left = self.read(0, repeated);
            let right = if clip.channels == 1 {
                left
            } else {
                self.read(1, repeated)
            };
            let [left, right] = self.tone.pass([left, right]);
            let mono = if self.dry == self.gains {
                0.0
            } else {
                f32::midpoint(left, right)
            };
            // Keep the last filtered value for the short release ramp when
            // another emitter takes this slot and its history immediately.
            if let Some((rooms, index)) = room {
                self.released_sample = self.settings.place.map(|_| {
                    rooms.process(
                        index,
                        f32::midpoint(left, right),
                        self.gains,
                        self.envelope.value,
                        config.ramp_frames,
                    )
                });
            }
            if let Some((hp, index)) = headphones
                && self.settings.place.is_some()
            {
                let input = self
                    .released_sample
                    .unwrap_or_else(|| f32::midpoint(left, right));
                let stereo = hp.process(index, input, self.gains[0], 1.0, config.ramp_frames);
                self.released_stereo = Some(stereo);
                frame[0] += stereo[0] * self.envelope.value;
                frame[1] += stereo[1] * self.envelope.value;
            } else if self.outgoing
                && let Some(stereo) = self.released_stereo
            {
                frame[0] += stereo[0] * self.envelope.value;
                frame[1] += stereo[1] * self.envelope.value;
            } else {
                self.released_stereo = None;
                let samples = [left, right];
                for (channel, output) in frame.iter_mut().enumerate() {
                    let gain = self.gains[channel];
                    let dry = self.dry[channel];
                    let sample = if let Some(filtered) = self.released_sample {
                        filtered * gain
                    } else if clip.channels == 1 || dry == gain {
                        samples[channel] * gain
                    } else if dry == 0.0 {
                        mono * gain
                    } else {
                        samples[channel] * dry + mono * (gain - dry)
                    };
                    *output += sample * self.envelope.value;
                }
            }
        }

        // A hold freezes the position immediately. Its current sample fades out and is also
        // the first sample of the release ramp.
        if !self.held {
            let length = f64::from(clip.frames);
            let next = self.position + f64::from(self.pitch);
            if next < length {
                self.position = next;
            } else if self.emitter.is_none() {
                // When the source runs out during a ramp, sustain its last readable
                // phase through the remaining release. Natural endings still end here.
                if !self.outgoing && !self.stop_after_start {
                    return false;
                }
                self.held = true;
            } else {
                // At most two wraps: pitch is at most 2 and a clip has at least one frame.
                self.position = next - length;
                if self.position >= length {
                    self.position -= length;
                }
            }
        }
        // Only the envelope changes the level during a hold or release ramp.
        if !self.outgoing && self.envelope.remaining == 0 {
            let step = config.glide_step;
            self.pitch = spatial::glide(self.pitch, self.settings.pitch, step);
            self.tone.share = spatial::glide(self.tone.share, self.tone.target, step);
            let unplaced = self.settings.place.is_none();
            for ((gain, dry), target) in self.gains.iter_mut().zip(&mut self.dry).zip(self.targets)
            {
                let dry_target = if unplaced { target } else { 0.0 };
                if clip.channels == 1 || (*dry == *gain && unplaced) {
                    *gain = spatial::glide(*gain, target, step);
                    *dry = *gain;
                } else if *dry == 0.0 && dry_target == 0.0 {
                    *gain = spatial::glide(*gain, target, step);
                } else {
                    let gain_delta = target - *gain;
                    let dry_delta = dry_target - *dry;
                    // For the two input coefficients, the sum of the absolute changes
                    // equals max(|gain_delta|, |dry_delta|).
                    let distance = gain_delta.abs().max(dry_delta.abs());
                    if distance <= step {
                        *gain = target;
                        *dry = dry_target;
                    } else {
                        let fraction = step / distance;
                        *gain += gain_delta * fraction;
                        *dry += dry_delta * fraction;
                    }
                }
            }
        }
        self.envelope.advance();
        true
    }

    pub(super) fn tail_done(&self) -> bool {
        self.envelope.remaining == 0
    }

    fn read(&self, channel: usize, repeated: bool) -> f32 {
        let clip = self.samples.get();
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "phase is within the clip's u32 frame range"
        )]
        let i = self.position as u32;
        let b = clip.sample(i, channel);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "cubic weights use the mix's f32 precision"
        )]
        let t = (self.position - f64::from(i)) as f32;
        if t == 0.0 {
            return b;
        }
        let last = clip.frames - 1;
        let before = i.checked_sub(1).unwrap_or(if repeated { last } else { 0 });
        let after = next(i, last, repeated);
        let a = clip.sample(before, channel);
        let c = clip.sample(after, channel);
        let d = clip.sample(next(after, last, repeated), channel);
        // Catmull-Rom in Horner form with exact samples at integer phase.
        b + 0.5
            * t
            * ((c - a) + t * ((2.0 * a - 5.0 * b + 4.0 * c - d) + t * (3.0 * (b - c) + d - a)))
    }
}

pub(super) fn range_ramp_frames(config: Config, gain: f32) -> Option<u32> {
    let frames = (f64::from(gain) / f64::from(config.glide_step)).ceil();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked frame range"
    )]
    (0.0..=f64::from(u32::MAX))
        .contains(&frames)
        .then(|| config.ramp_frames.max(frames as u32))
}

fn target_gains(
    settings: VoiceSettings,
    listener: Listener,
    mode: SpatialMode,
    emitter: bool,
) -> [f32; 2] {
    if emitter && mode == SpatialMode::Headphones && settings.place.is_some() {
        [spatial::distance_gain(settings, listener); 2]
    } else {
        spatial::gains(settings, listener)
    }
}

fn next(frame: u32, last: u32, repeated: bool) -> u32 {
    if frame < last {
        frame + 1
    } else if repeated {
        0
    } else {
        last
    }
}

/// The low-pass of a voice, before its gains: treble lost to distance and to walls.
struct Tone {
    /// The share of the way to the next sample gone in a frame. One passes samples untouched.
    share: f32,
    target: f32,
    kept: [f32; 2],
}

impl Tone {
    fn new(share: f32) -> Self {
        Self {
            share,
            target: share,
            kept: [0.0; 2],
        }
    }

    #[expect(
        clippy::float_cmp,
        reason = "an open voice keeps the bits of its samples"
    )]
    fn pass(&mut self, samples: [f32; 2]) -> [f32; 2] {
        if self.share == 1.0 {
            self.kept = samples;
        } else {
            for (kept, sample) in self.kept.iter_mut().zip(samples) {
                *kept += self.share * (sample - *kept);
            }
        }
        self.kept
    }
}

pub(super) struct Envelope {
    pub(super) value: f32,
    start: f32,
    target: f32,
    length: u32,
    remaining: u32,
}

impl Default for Envelope {
    fn default() -> Self {
        Self {
            value: 1.0,
            start: 1.0,
            target: 1.0,
            length: 1,
            remaining: 0,
        }
    }
}

impl Envelope {
    pub(super) fn to(&mut self, target: f32, frames: u32) {
        self.start = self.value;
        self.target = target;
        self.length = frames;
        self.remaining = frames;
    }

    pub(super) fn restart(&mut self, frames: u32) {
        self.value = 0.0;
        self.to(1.0, frames);
    }

    pub(super) fn advance(&mut self) {
        if self.remaining != 0 {
            self.remaining -= 1;
            self.value = self.target
                + (self.start - self.target) * (self.remaining as f32 / self.length as f32);
        }
    }
}
