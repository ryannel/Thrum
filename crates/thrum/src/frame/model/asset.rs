//! Models from the game's `assets/` folder, their clips, and what a model plays.
use crate::{
    Data, Num, Seconds, Tick, Vec3,
    data::{DataReader, DataWriter, InvalidData, schema_id},
    frame::look::named,
};

/// The identity of a model or clip in the asset catalog.
///
/// A [`Model`](crate::Model) holds up to three, and a game may hold thousands of models.
#[derive(Clone, Copy)]
#[repr(C, packed(8))]
pub(crate) struct Name {
    pub(crate) id: u128,
    pub(crate) label: Option<&'static str>,
}
named!(Name);

/// One glTF or GLB file in the game's `assets/` folder, and the box around it at rest.
///
/// The asset catalog has a constant for each: `art::props::CRATE` is `assets/props/crate.glb`.
///
/// ```
/// use thrum::prelude::*;
/// const CRATE: ModelAsset = ModelAsset::new("props/crate", [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5]);
/// let _crate = Model::new(CRATE);
/// ```
#[derive(Data, Copy)]
pub struct ModelAsset {
    pub(crate) name: Name,
    pub(crate) low: Vec3,
    pub(crate) high: Vec3,
}

const fn point([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::lit(x, y, z)
}

impl ModelAsset {
    /// Name a model of the asset catalog and give the lowest and highest corners of its box, in
    /// metres. The catalog writes this.
    ///
    /// ```
    /// const LAMP: thrum::ModelAsset =
    ///     thrum::ModelAsset::new("lamp", [-0.2, 0.0, -0.2], [0.2, 1.4, 0.2]);
    /// ```
    pub const fn new(name: &'static str, low: [f32; 3], high: [f32; 3]) -> Self {
        Self {
            name: Name {
                id: schema_id(name, &[]),
                label: Some(name),
            },
            low: point(low),
            high: point(high),
        }
    }

    /// The model's width, height and depth in its file, in metres.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const CRATE: ModelAsset = ModelAsset::new("crate", [-1.0, 0.0, -1.0], [1.0, 1.0, 1.0]);
    /// assert_eq!(CRATE.size(), vec3(2, 1, 2));
    /// ```
    pub fn size(self) -> Vec3 {
        self.high - self.low
    }

    /// The middle of the box.
    pub(crate) fn middle(self) -> Vec3 {
        (self.low + self.high) / 2
    }
}

/// One clip of a model in the asset catalog, such as `art::fox::RUN`.
///
/// ```
/// use thrum::prelude::*;
/// const RUN: ModelClip = ModelClip::new("fox", "Run", 0.8);
/// assert_eq!(RUN.length(), seconds(0.8));
/// ```
#[derive(Data, Copy)]
pub struct ModelClip {
    /// Its identity holds its model's.
    pub(crate) clip: Name,
    pub(crate) seconds: Seconds,
}

impl ModelClip {
    /// Name a clip of a model in the asset catalog and give its length in seconds. The catalog
    /// writes this.
    ///
    /// ```
    /// const RUN: thrum::ModelClip = thrum::ModelClip::new("fox", "Run", 0.8);
    /// ```
    pub const fn new(model: &'static str, clip: &'static str, seconds: f64) -> Self {
        Self {
            clip: Name {
                id: Self::id(schema_id(model, &[]), clip),
                label: Some(clip),
            },
            seconds: Seconds::lit(seconds),
        }
    }

    /// The identity of the clip named `clip` of the model with this one.
    pub(crate) const fn id(model: u128, clip: &str) -> u128 {
        schema_id(clip, &[model])
    }

    /// How long the clip is at its own speed.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const BITE: ModelClip = ModelClip::new("fox", "Bite", 0.5);
    /// fn bite(tick: Tick, cooldown: &mut Timer) { cooldown.start(tick, BITE.length()); }
    /// ```
    pub fn length(self) -> Seconds {
        self.seconds
    }

    /// Play the clip once and hold its end.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const BITE: ModelClip = ModelClip::new("fox", "Bite", 0.5);
    /// fn bite(fox: &mut Model, tick: Tick) { fox.play(BITE.once(), tick); }
    /// ```
    pub fn once(self) -> Play {
        Play {
            looping: false,
            ..self.into()
        }
    }

    /// Play the clip at a multiple of its own speed. Under zero, it plays backwards.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const RUN: ModelClip = ModelClip::new("fox", "Run", 0.8);
    /// fn hurry(fox: &mut Model, tick: Tick) { fox.play(RUN.speed(1.5), tick); }
    /// ```
    pub fn speed(self, speed: impl Into<Num>) -> Play {
        Play::from(self).speed(speed)
    }

    /// Play the clip, taking this long to blend out of the one before it.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const IDLE: ModelClip = ModelClip::new("fox", "Idle", 2.0);
    /// fn settle(fox: &mut Model, tick: Tick) { fox.play(IDLE.blend(seconds(0.5)), tick); }
    /// ```
    pub fn blend(self, time: Seconds) -> Play {
        Play::from(self).blend(time)
    }
}

/// A clip with how to play it: over and over at its own speed, after a blend of a fifth of a
/// second out of the clip before it, unless a call says otherwise.
///
/// ```
/// use thrum::prelude::*;
/// const JUMP: ModelClip = ModelClip::new("fox", "Jump", 0.6);
/// let _jump: thrum::Play = JUMP.once().speed(1.2).blend(seconds(0.05));
/// ```
#[derive(Data, Copy)]
pub struct Play {
    pub(crate) clip: ModelClip,
    pub(crate) speed: Num,
    pub(crate) looping: bool,
    pub(crate) blend: Num,
}

impl From<ModelClip> for Play {
    fn from(clip: ModelClip) -> Self {
        Self {
            clip,
            speed: Num::ONE,
            looping: true,
            blend: Num::ratio(1, 5),
        }
    }
}

impl Play {
    /// Play the clip once and hold its end.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const BITE: ModelClip = ModelClip::new("fox", "Bite", 0.5);
    /// let _bite = BITE.speed(2).once();
    /// ```
    #[must_use]
    pub const fn once(mut self) -> Self {
        self.looping = false;
        self
    }

    /// Play the clip at a multiple of its own speed. Under zero, it plays backwards.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const BITE: ModelClip = ModelClip::new("fox", "Bite", 0.5);
    /// let _quick = BITE.once().speed(2);
    /// ```
    #[must_use]
    pub fn speed(mut self, speed: impl Into<Num>) -> Self {
        self.speed = speed.into();
        self
    }

    /// Take this long to blend out of the clip before it, or no time to cut.
    ///
    /// ```
    /// use thrum::prelude::*;
    /// const BITE: ModelClip = ModelClip::new("fox", "Bite", 0.5);
    /// let _sudden = BITE.once().blend(Seconds::ZERO);
    /// ```
    #[must_use]
    pub fn blend(mut self, time: Seconds) -> Self {
        self.blend = time.num();
        self
    }

    /// Seconds into the clip where playing it starts.
    fn start(&self) -> Num {
        if self.speed < 0 && !self.looping {
            self.clip.seconds.num()
        } else {
            Num::ZERO
        }
    }
}

/// A clip at a moment, in seconds that count on past a loop's end.
#[derive(Data, Copy)]
pub(crate) struct Moment {
    pub(crate) clip: ModelClip,
    pub(crate) looping: bool,
    speed: Num,
    at: Num,
}

impl Moment {
    /// Seconds into the clip `elapsed` seconds after this moment.
    pub(crate) fn seconds(&self, elapsed: f32) -> f32 {
        let shown = self.at.float() + self.speed.float() * elapsed;
        let length = self.clip.seconds.num().float();
        if !self.looping {
            shown.clamp(0.0, length.max(0.0))
        } else if length > 0.0 {
            shown.rem_euclid(length)
        } else {
            0.0
        }
    }

    fn after(mut self, elapsed: Num) -> Self {
        self.at = crate::num(self.seconds(elapsed.float()));
        self
    }
}

/// What a model plays from some moment on, which its owner keeps on its own clock.
#[derive(Data, Copy)]
pub(crate) struct Playing {
    pub(crate) to: Moment,
    pub(crate) from: Option<Moment>,
    blend: Num,
    /// Seconds of the blend that had gone by at that moment.
    blended: Num,
}

impl Playing {
    fn new(play: Play, from: Option<Moment>) -> Self {
        Self {
            to: Moment {
                clip: play.clip,
                looping: play.looping,
                speed: play.speed,
                at: play.start(),
            },
            from: from.filter(|_| play.blend > 0),
            blend: play.blend,
            blended: Num::ZERO,
        }
    }

    /// What plays once `play` is asked for, `elapsed` seconds after `old` began. `None` when it
    /// plays already, so asking in every tick or picture changes nothing.
    pub(crate) fn next(old: Option<(Self, Num)>, play: Play) -> Option<Self> {
        let Some((old, elapsed)) = old else {
            return Some(Self::new(play, None));
        };
        if old.to.clip != play.clip || old.to.looping != play.looping {
            return Some(Self::new(play, Some(old.to.after(elapsed))));
        }
        (old.to.speed != play.speed).then(|| {
            let blended = old.blended + elapsed;
            let mut to = old.to.after(elapsed);
            to.speed = play.speed;
            Self {
                to,
                from: old
                    .from
                    .filter(|_| blended < old.blend)
                    .map(|from| from.after(elapsed)),
                blend: old.blend,
                blended,
            }
        })
    }

    /// The pose `elapsed` seconds after this began.
    pub(crate) fn pose(&self, elapsed: f32) -> PlayedPose {
        let blend = self.blend.float();
        let gone = self.blended.float() + elapsed;
        let share = if blend > 0.0 { gone / blend } else { 1.0 };
        let moment = |of: &Moment| (of.clip, of.seconds(elapsed), of.looping);
        PlayedPose {
            to: moment(&self.to),
            from: self.from.as_ref().filter(|_| share < 1.0).map(moment),
            blend: if self.from.is_some() {
                share.clamp(0.0, 1.0)
            } else {
                1.0
            },
        }
    }
}

/// A pose of a model: clips with the seconds into each and whether they loop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PlayedPose {
    pub(crate) to: (ModelClip, f32, bool),
    pub(crate) from: Option<(ModelClip, f32, bool)>,
    /// How much of `to` shows.
    pub(crate) blend: f32,
}

/// A model's clip on the game's clock.
#[derive(Data, Copy)]
pub(crate) struct Played {
    playing: Playing,
    since: u64,
}

impl Played {
    pub(crate) fn since_the_start(play: Play) -> Self {
        Self {
            playing: Playing::new(play, None),
            since: 0,
        }
    }

    pub(crate) fn clip(&self) -> ModelClip {
        self.playing.to.clip
    }

    fn elapsed(&self, tick: Tick) -> Num {
        Seconds::from_ticks(tick.number.0.saturating_sub(self.since), tick.rate).num()
    }

    /// Change `played` to play `play` from `tick` on.
    pub(crate) fn play(played: &mut Option<Self>, play: Play, tick: Tick) {
        let old = played.map(|old| (old.playing, old.elapsed(tick)));
        if let Some(playing) = Playing::next(old, play) {
            *played = Some(Self {
                playing,
                since: tick.number.0,
            });
        }
    }

    pub(crate) fn finished(&self, tick: Tick) -> bool {
        let to = &self.playing.to;
        let at = to.seconds(self.elapsed(tick).float());
        !to.looping
            && if to.speed < 0 {
                at <= 0.0
            } else {
                at >= to.clip.seconds.num().float()
            }
    }

    /// The pose in a picture `alpha` of the way from the tick before `tick` to it.
    pub(crate) fn pose(&self, tick: u64, alpha: f32, rate: u32) -> PlayedPose {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a clip that plays for two months is still smooth"
        )]
        let ticks = tick.saturating_sub(self.since) as f64 - 1.0 + f64::from(alpha);
        #[expect(clippy::cast_possible_truncation, reason = "seconds of a pose")]
        let elapsed = (ticks / f64::from(rate)) as f32;
        self.playing.pose(elapsed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE: ModelClip = ModelClip::new("fox", "Idle", 2.0);
    const RUN: ModelClip = ModelClip::new("fox", "Run", 0.5);

    #[test]
    fn a_model_stays_small_enough_to_copy() {
        let bytes = size_of::<crate::Model>();
        assert!(bytes <= 256, "a model is {bytes} bytes");
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-4, "{a} is not {b}");
    }

    /// The pose a model shows in the picture of `tick` itself.
    fn at(played: Option<Played>, tick: u64) -> PlayedPose {
        played.expect("a clip").pose(tick, 1.0, 60)
    }

    #[test]
    fn a_clip_blends_out_of_the_one_before_and_goes_round() {
        let mut played = None;
        Played::play(&mut played, IDLE.into(), Tick::test(10));
        assert_eq!(at(played, 10).to, (IDLE, 0.0, true));
        assert_eq!(at(played, 10).blend.to_bits(), 1.0_f32.to_bits());
        // Asked for again, it plays on.
        Played::play(&mut played, IDLE.into(), Tick::test(40));
        near(at(played, 40).to.1, 0.5);
        Played::play(&mut played, RUN.into(), Tick::test(40));
        let pose = at(played, 46);
        near(pose.to.1, 0.1);
        near(pose.blend, 0.5);
        near(pose.from.expect("the clip before").1, 0.6);
        let later = at(played, 40 + 45);
        assert_eq!((later.to.0, later.from), (RUN, None));
        near(later.to.1, 0.25);
        // A picture between two ticks shows a moment between them.
        near(played.expect("a clip").pose(47, 0.5, 60).to.1, 6.5 / 60.0);
    }

    #[test]
    fn a_new_speed_goes_on_from_where_the_clip_is() {
        let mut played = None;
        Played::play(&mut played, IDLE.into(), Tick::test(0));
        Played::play(&mut played, RUN.into(), Tick::test(60));
        Played::play(&mut played, RUN.speed(2), Tick::test(66));
        let pose = at(played, 66);
        near(pose.to.1, 0.1);
        near(pose.blend, 0.5);
        near(at(played, 69).to.1, 0.2);
        near(at(played, 69).blend, 0.75);
    }

    #[test]
    fn a_clip_played_once_holds_its_end_and_says_so() {
        let mut played = None;
        Played::play(&mut played, RUN.once(), Tick::test(0));
        let ended =
            |played: Option<Played>, tick| played.expect("a clip").finished(Tick::test(tick));
        assert!(!ended(played, 29));
        assert!(ended(played, 30));
        near(at(played, 90).to.1, 0.5);
        Played::play(
            &mut played,
            RUN.once().speed(-1).blend(Seconds::ZERO),
            Tick::test(90),
        );
        near(at(played, 96).to.1, 0.4);
        assert!(ended(played, 121) && !ended(played, 119));
        let mut back = None;
        Played::play(&mut back, RUN.once().speed(-1), Tick::test(0));
        near(at(back, 6).to.1, 0.4);
    }
}
