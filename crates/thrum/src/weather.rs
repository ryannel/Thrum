//! Weather that rules read and change: cloud, wind, rain and how wet the ground is.
//!
//! [`Weather`] holds where a turn comes from, where it goes and how far it is, and its present
//! value is worked out from those, so nothing drifts and a turn lands exactly. What must not jump
//! when a rule replaces the whole value is in [`Air`]: how far the wind has carried the clouds and
//! how wet the ground is. The world keeps one `Air` across its scenes. Only the step moves it on,
//! and every `Weather` a rule reads holds a copy. So a game that saves its weather saves the air
//! too, and [`Weather::join`] takes it back when that save is restored.

use crate::{Angle, Data, Num, Seconds, Vec3, num, vec3};

mod cover;
mod thunderhead;

pub use thunderhead::Thunderhead;

/// Parts of a metre in which the air's travel is counted.
const PARTS: i64 = 65_536;
/// Parts of a metre in which a gust's phase is counted. Three waves of whole cycles in
/// `GUST_TILE` metres keep every phase exact in a [`Num`].
const GUST_PARTS: i64 = 1024;
const GUST_TILE: i64 = 1024;
/// Whole cycles along x and z in one tile, and each wave's share of the gust.
const GUSTS: [([i64; 2], f32); 3] = [([7, 2], 0.2), ([-5, 13], 0.12), ([19, 11], 0.08)];
/// The most a rule may ask of the wind, in metres a second.
const WIND_LIMIT: f32 = 200.0;

/// What the air has done since the game's first weather.
#[derive(Data, Copy)]
pub(crate) struct Air {
    /// How far the wind near the ground has carried the air along x and z, in `PARTS` of a metre.
    travel: [i64; 2],
    /// The same, one tick before.
    before: [i64; 2],
    age: u64,
    wetness: Num,
    rate: u32,
    /// The thunderhead that a rule called up.
    tower: Option<thunderhead::Called>,
}

impl Air {
    fn new(rate: u32) -> Self {
        Self {
            travel: [0; 2],
            before: [0; 2],
            age: 0,
            wetness: Num::ZERO,
            rate,
            tower: None,
        }
    }

    /// How far the clouds have been carried, in `PARTS` of a metre. They are high, where the wind is
    /// about twice what it is at the ground.
    fn carried(&self) -> [i64; 2] {
        self.travel.map(|axis| axis.wrapping_mul(2))
    }

    fn step(&mut self, wind: Vec3, rain: Num) {
        self.before = self.travel;
        for (travel, speed) in self.travel.iter_mut().zip([wind.x, wind.z]) {
            let parts = (speed * num(65_536.0) / self.rate).round().to_i32();
            *travel = travel.wrapping_add(i64::from(parts));
        }
        self.age += 1;
        let minutes = Num::ONE / (60 * self.rate);
        self.wetness = if rain > Num::ZERO {
            self.wetness + (Num::ONE - self.wetness) * (rain / 6 * minutes).min(Num::ONE)
        } else {
            (self.wetness - num(0.1) * minutes).max(Num::ZERO)
        };
        self.tower = self.tower.filter(|called| !called.is_gone(self));
    }

    /// The same air in a world that ticks at another rate.
    fn at(mut self, rate: u32) -> Self {
        self.age = in_rate(self.age, self.rate, rate);
        self.tower = self.tower.map(|called| called.at_rate(self.rate, rate));
        self.rate = rate;
        self
    }

    /// The share of the mean wind that blows at a point, from 0.6 to 1.4.
    fn gust(&self, point: Vec3) -> Num {
        let at = [point.x, point.z].map(|axis| {
            let parts = GUST_PARTS as f32;
            i64::from((axis * parts).round().to_i32())
        });
        let from = |axis: usize| at[axis] - self.travel[axis] / (PARTS / GUST_PARTS);
        let [x, z] = [from(0), from(1)];
        let tile = GUST_TILE * GUST_PARTS;
        GUSTS
            .iter()
            .fold(Num::ONE, |gust, &([along_x, along_z], share)| {
                let phase = (along_x * x + along_z * z).rem_euclid(tile);
                gust + Angle::turns(Num::from(phase) / Num::from(tile)).sin() * share
            })
    }
}

/// The wind near the ground as a picture shows it.
#[cfg(feature = "play")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Breeze {
    /// The mean wind along x and z, in metres a second.
    pub(crate) wind: [f32; 2],
    /// How far it has carried the air, in metres.
    pub(crate) travel: [f64; 2],
}

/// Whole cycles of each gust along x and z in 1,024 m, and its share, as [`Air::gust`] has them.
#[cfg(feature = "play")]
pub(crate) fn gusts() -> [[f32; 3]; 3] {
    #[expect(clippy::cast_precision_loss, reason = "a few cycles")]
    GUSTS.map(|([x, z], share)| [x as f32, z as f32, share])
}

/// How many ticks of another rate take as long as these.
fn in_rate(ticks: u64, from: u32, to: u32) -> u64 {
    if from == to {
        ticks
    } else {
        Seconds::from_ticks(ticks, from).ticks(to)
    }
}

/// One state of the sky.
#[derive(Data, Copy)]
struct Conditions {
    /// The share of the sky that is cloud.
    cover: Num,
    /// The kind of cloud: 0 is a storm's deck and 1 is separate heaps.
    kind: Num,
    wind: Vec3,
    rain: Num,
}

impl Conditions {
    const fn new(cover: f32, kind: f32, wind: f32, rain: f32) -> Self {
        Self {
            cover: num(cover),
            kind: num(kind),
            wind: Vec3::lit(wind, 0.0, 0.0),
            rain: num(rain),
        }
    }

    /// The same sky, with a kind of cloud that can cover as much of it as is asked for.
    fn covering(self) -> Self {
        Self {
            kind: cover::covering(self.kind, self.cover),
            ..self
        }
    }

    /// The state `share` of the way through a turn.
    ///
    /// Out of a clear sky and into one, cloud keeps its kind and gathers or goes. Between two skies
    /// with cloud the kind moves so that the sky closes, or opens, at an even pace.
    fn turned(self, to: Self, share: Num) -> Self {
        let clear = |side: &Self| side.cover <= Num::ZERO;
        if share >= Num::ONE {
            return to;
        }
        if share <= Num::ZERO && !clear(&self) {
            return self;
        }
        let even = smooth(share);
        let (cover, kind) = if clear(&self) {
            // There is no cloud to show that the kind changes at once.
            (blend(self.cover, to.cover, even), to.kind)
        } else if clear(&to) {
            (blend(self.cover, to.cover, even), self.kind)
        } else if closed(self.kind) <= closed(to.kind) {
            self.closing(to, even)
        } else {
            to.closing(self, Num::ONE - even)
        };
        let rain = if to.rain > self.rain {
            part(share, 0.5, 1.0)
        } else {
            part(share, 0.0, 0.33)
        };
        Self {
            cover,
            kind,
            wind: self.wind + (to.wind - self.wind) * share,
            rain: blend(self.rain, to.rain, rain),
        }
    }

    /// The cover and the kind on the way from this sky to one whose kind is more closed.
    ///
    /// Heaps grow until they are banks, and from there the cover follows what each kind can cover.
    fn closing(&self, shut: Self, even: Num) -> (Num, Num) {
        let [from, end] = [closed(self.kind), closed(shut.kind)];
        if from == end {
            let kind = blend(self.kind, shut.kind, even);
            return (blend(self.cover, shut.cover, even), kind);
        }
        let kind = kind_of(blend(from, end, even));
        let heaps = part(BANKS, from.float(), end.float());
        // What the first banks cover, and how far they have closed since.
        let first = kind_of(from.max(BANKS).min(end));
        let [least, now, most] = [first, kind, shut.kind].map(cover::most);
        let banks = if heaps > Num::ZERO {
            let share = shut.cover * least / most;
            share.clamp(self.cover.min(shut.cover), self.cover.max(shut.cover))
        } else {
            self.cover
        };
        let closed = if even <= heaps {
            Num::ZERO
        } else if most > least {
            ((now - least) / (most - least)).clamp(Num::ZERO, Num::ONE)
        } else {
            (even - heaps) / (Num::ONE - heaps)
        };
        // Heaps that are nearly banks still take a while to grow.
        let grown = if heaps > Num::ZERO {
            (even / heaps.max(num(0.2))).min(Num::ONE)
        } else {
            Num::ONE
        };
        let cover = blend(self.cover, blend(banks, shut.cover, closed), grown);
        (cover, kind)
    }
}

fn blend(from: Num, to: Num, share: Num) -> Num {
    from + (to - from) * share
}

/// How closed the sky looks under each kind of cloud, from heaps through banks to a storm's deck.
/// Nearly all of the closing happens between the kinds 0.55 and 0.42.
const CLOSED: [(f32, f32); 6] = [
    (0.0, 1.0),
    (0.3, 0.667),
    (0.4, 0.55),
    (0.6, 0.47),
    (0.75, 0.42),
    (1.0, 0.0),
];
/// How closed the sky looks where heaps have become banks.
const BANKS: Num = num(0.3);

fn closed(kind: Num) -> Num {
    along(&CLOSED.map(|(closed, kind)| (-kind, closed)), -kind)
}

fn kind_of(closed: Num) -> Num {
    along(&CLOSED, closed)
}

/// The value at `at` on the line through these points.
fn along(points: &[(f32, f32)], at: Num) -> Num {
    let mut value = num(points[0].1);
    for pair in points.windows(2) {
        let [(from, start), (to, end)] = [pair[0], pair[1]];
        value += num(end - start) * part(at, from, to);
    }
    value
}

/// How far `share` is through the part of a turn from `start` to `end`.
fn part(share: Num, start: f32, end: f32) -> Num {
    ((share - start) / (num(end) - start)).clamp(Num::ZERO, Num::ONE)
}

fn smooth(share: Num) -> Num {
    share * share * (num(3.0) - share * 2)
}

/// The weather of a scene: its clouds, its wind, its rain and how wet the ground is.
///
/// A scene has weather when its description says `scene.weather(..)`. Rules then read it as
/// `Res<Weather>` and change it as `ResMut<Weather>`.
/// ```
/// use thrum::prelude::*;
/// #[derive(Resource)] struct Boss { angry: bool }
/// fn field(scene: &mut Scene) {
///     scene.weather(Weather::fair());
///     scene.rules(mood);
/// }
/// fn mood(mut weather: ResMut<Weather>, boss: Res<Boss>) {
///     let next = if boss.angry { Weather::storm() } else { Weather::fair() };
///     weather.turn_to(next, seconds(40));
/// }
/// let mut game = Game::new("Field").resource(Boss { angry: true }).scene(field).test().unwrap();
/// game.step_for(seconds(41)).unwrap();
/// assert_eq!(game.resource::<Weather>().unwrap().rain_now(), 30);
/// ```
#[derive(crate::Resource, Copy)]
pub struct Weather {
    from: Conditions,
    to: Conditions,
    /// What the last turn was asked for. A setter moves `from` and `to` away from it, and asking
    /// for the same weather again must still change nothing.
    asked: Conditions,
    /// The turn's length, and how many ticks of it have gone. Both are zero between turns. A weather
    /// that is in no world yet cannot know how long a tick is, so the length is a time.
    length: Seconds,
    gone: u64,
    air: Air,
}

impl Weather {
    fn of(cover: f32, kind: f32, wind: f32, rain: f32) -> Self {
        let now = Conditions::new(cover, kind, wind, rain);
        Self {
            from: now,
            to: now,
            asked: now,
            length: Seconds::ZERO,
            gone: 0,
            // The rate of the world replaces this one in `join`.
            air: Air::new(60),
        }
    }

    /// No cloud, and a wind of 2 metres a second.
    /// ```
    /// assert_eq!(thrum::Weather::clear().cover_now(), 0);
    /// ```
    pub fn clear() -> Self {
        Self::of(0.0, 1.0, 2.0, 0.0)
    }

    /// Scattered heaps of cloud, and a wind of 4 metres a second.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Weather::fair().wind_now(), vec3(4, 0, 0));
    /// ```
    pub fn fair() -> Self {
        Self::of(0.42, 1.0, 4.0, 0.0)
    }

    /// Broken banks of cloud, and a wind of 6 metres a second.
    /// ```
    /// use thrum::Weather;
    /// assert!(Weather::cloudy().cover_now() > Weather::fair().cover_now());
    /// ```
    pub fn cloudy() -> Self {
        Self::of(0.6, 0.667, 6.0, 0.0)
    }

    /// A closed grey deck, and a wind of 5 metres a second.
    /// ```
    /// assert_eq!(thrum::Weather::overcast().cover_now(), 1);
    /// ```
    pub fn overcast() -> Self {
        Self::of(1.0, 0.33, 5.0, 0.0)
    }

    /// A closed deck, a wind of 8 metres a second and 6 mm of rain an hour.
    /// ```
    /// assert_eq!(thrum::Weather::rainy().rain_now(), 6);
    /// ```
    pub fn rainy() -> Self {
        Self::of(1.0, 0.17, 8.0, 6.0)
    }

    /// A low dark deck, a wind of 16 metres a second and 30 mm of rain an hour.
    /// ```
    /// assert_eq!(thrum::Weather::storm().rain_now(), 30);
    /// ```
    pub fn storm() -> Self {
        Self::of(1.0, 0.0, 16.0, 30.0)
    }

    /// This weather with another wind: the way the air moves, in metres a second. Its height is ignored.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Weather::fair().wind(vec3(0, 0, -8)).wind_now(), vec3(0, 0, -8));
    /// ```
    #[must_use]
    pub fn wind(mut self, wind: Vec3) -> Self {
        self.set_wind(wind);
        self.asked = self.to;
        self
    }

    /// This weather with this much rain, in millimetres an hour.
    /// ```
    /// use thrum::Weather;
    /// assert_eq!(Weather::storm().rain(0).rain_now(), 0);
    /// ```
    #[must_use]
    pub fn rain(mut self, mm_an_hour: impl Into<Num>) -> Self {
        self.set_rain(mm_an_hour);
        self.asked = self.to;
        self
    }

    /// This weather with this share of the sky in cloud, from 0 to 1. Banks and decks close the sky at 1,
    /// and the heaps of a fair sky stand apart at any share.
    /// ```
    /// use thrum::{Weather, num};
    /// assert_eq!(Weather::fair().cover(0.25).cover_now(), num(0.25));
    /// ```
    #[must_use]
    pub fn cover(mut self, share: impl Into<Num>) -> Self {
        self.set_cover(share);
        self.asked = self.to;
        self
    }

    /// Turn to another weather over a time. Asking again for the weather it was last asked for
    /// changes nothing, so a rule may say this every tick, and what a setter changed stays changed.
    /// ```
    /// use thrum::prelude::*;
    /// fn worsen(mut weather: ResMut<Weather>) { weather.turn_to(Weather::storm(), seconds(40)); }
    /// ```
    pub fn turn_to(&mut self, next: Self, over: Seconds) {
        if next.asked == self.asked {
            return;
        }
        let from = self.now();
        *self = Self {
            from,
            to: next.to,
            asked: next.asked,
            length: over,
            gone: 0,
            air: self.air,
        };
        self.settle();
    }

    /// Change the wind from this tick, and leave the rest of a turn alone.
    /// ```
    /// use thrum::prelude::*;
    /// fn call_wind(mut weather: ResMut<Weather>, tick: Tick) {
    ///     let raised = weather.wind_now() + vec3(3, 0, 0) * tick.dt();
    ///     weather.set_wind(raised);
    /// }
    /// ```
    pub fn set_wind(&mut self, wind: Vec3) {
        let limit = |axis: Num| axis.clamp(-WIND_LIMIT, WIND_LIMIT);
        let wind = vec3(limit(wind.x), 0, limit(wind.z));
        self.from.wind = wind;
        self.to.wind = wind;
    }

    /// Change the rain from this tick, in millimetres an hour, and leave the rest of a turn alone.
    /// ```
    /// fn stop(mut weather: thrum::ResMut<'_, thrum::Weather>) { weather.set_rain(0); }
    /// ```
    pub fn set_rain(&mut self, mm_an_hour: impl Into<Num>) {
        let rain = mm_an_hour.into().max(Num::ZERO);
        self.from.rain = rain;
        self.to.rain = rain;
    }

    /// Change the share of the sky in cloud from this tick, and leave the rest of a turn alone.
    /// ```
    /// fn part(mut weather: thrum::ResMut<'_, thrum::Weather>) { weather.set_cover(0.3); }
    /// ```
    pub fn set_cover(&mut self, share: impl Into<Num>) {
        let cover = share.into().clamp(Num::ZERO, Num::ONE);
        self.from.cover = cover;
        self.to.cover = cover;
    }

    /// How hard it rains, in millimetres an hour.
    /// ```
    /// fn wet(weather: thrum::Res<'_, thrum::Weather>) -> bool { weather.rain_now() > 0 }
    /// ```
    pub fn rain_now(&self) -> Num {
        self.now().rain
    }

    /// The mean wind in metres a second, without its gusts.
    /// ```
    /// use thrum::prelude::*;
    /// assert_eq!(Weather::storm().wind_now(), vec3(16, 0, 0));
    /// ```
    pub fn wind_now(&self) -> Vec3 {
        self.now().wind
    }

    /// The wind at a place in metres a second, with its gusts, from 0.6 to 1.4 of the mean.
    /// A gust rides with the air. The height of the place is ignored.
    /// ```
    /// use thrum::prelude::*;
    /// #[derive(Component)] struct Kite;
    /// fn fly(weather: Res<Weather>, mut kites: Query<&mut Transform3d, With<Kite>>, tick: Tick) {
    ///     for at in &mut kites { at.position += weather.wind_at(at.position) * tick.dt(); }
    /// }
    /// ```
    pub fn wind_at(&self, point: Vec3) -> Vec3 {
        self.wind_now() * self.air.gust(point)
    }

    /// How much of the sky is cloud, from 0 to 1.
    /// ```
    /// assert_eq!(thrum::Weather::storm().cover_now(), 1);
    /// ```
    pub fn cover_now(&self) -> Num {
        self.now().cover
    }

    /// How wet open ground is, from 0 to 1. It rises in minutes of the weather's rain and takes longer
    /// to dry. A thunderhead's own rain falls at one place, and is not in it.
    /// ```
    /// use thrum::prelude::*;
    /// fn grip(weather: Res<Weather>) -> Num { Num::ONE - weather.wetness_now() * 0.4 }
    /// ```
    pub fn wetness_now(&self) -> Num {
        self.air.wetness
    }

    fn now(&self) -> Conditions {
        let length = self.ticks();
        if self.gone >= length {
            self.to.covering()
        } else {
            let share = Num::ratio(self.gone, length);
            self.from.turned(self.to.covering(), share)
        }
    }

    /// The turn's length in ticks of the world.
    fn ticks(&self) -> u64 {
        self.length.ticks(self.air.rate)
    }

    /// Forget a turn that has ended, so that two weathers that are the same compare the same.
    fn settle(&mut self) {
        if self.gone >= self.ticks() {
            self.from = self.to;
            self.length = Seconds::ZERO;
            self.gone = 0;
        }
    }

    fn step(&mut self) {
        if self.length > Seconds::ZERO {
            self.gone += 1;
            self.settle();
        }
        let now = self.now();
        self.air.step(now.wind, now.rain);
    }

    /// The wind of a picture `share` of the way from the last tick but one to the last.
    #[cfg(feature = "play")]
    pub(crate) fn breeze(&self, share: f64) -> Breeze {
        let air = &self.air;
        let wind = self.wind_now();
        Breeze {
            wind: [wind.x, wind.z].map(Num::float),
            travel: [0, 1].map(|axis| {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "2^53 parts are 137 million kilometres"
                )]
                let [from, to] = [air.before, air.travel].map(|at| at[axis] as f64 / PARTS as f64);
                from + (to - from) * share
            }),
        }
    }

    /// The sky a picture shows. A paused game shows its last tick, and the clouds stand still.
    #[cfg(feature = "outdoors")]
    pub(crate) fn shown(&self, paused: bool) -> Shown {
        let now = self.now();
        let number = |value: Num| f64::from(value.float());
        let metres = |parts: [i64; 2]| {
            #[expect(
                clippy::cast_precision_loss,
                reason = "2^53 parts are 137 million kilometres"
            )]
            parts.map(|axis| 2.0 * axis as f64 / PARTS as f64)
        };
        let air = &self.air;
        Shown {
            coverage: number(cover::coverage(now.kind, now.cover)),
            kind: number(now.kind),
            wind: [now.wind.x, now.wind.z].map(|axis| 2.0 * number(axis)),
            travel: metres(air.travel),
            before: metres(if paused { air.travel } else { air.before }),
            #[expect(clippy::cast_precision_loss, reason = "a tick count fits")]
            age: air.age as f64 / f64::from(air.rate),
            tower: air.tower.map(|called| called.drawn(air)),
        }
    }

    /// Take on the air of the world that a rule or a scene brings this weather to.
    ///
    /// The air that has blown for longer stays. A weather just made, or one that a rule kept from
    /// earlier, takes the world's, so no cloud jumps. A world that a save is restored to starts with
    /// new air, so the weather from the save brings its own.
    pub(crate) fn join(&mut self, world: Air) {
        self.gone = in_rate(self.gone, self.air.rate, world.rate);
        let own = self.air.at(world.rate);
        self.air = if own.age > world.age {
            own
        } else {
            let called = || {
                own.tower
                    .and_then(|called| called.just_called(&own, &world))
            };
            Air {
                tower: world.tower.or_else(called),
                ..world
            }
        };
    }

    pub(crate) fn air(&self) -> Air {
        self.air
    }
}

/// The clouds of one tick, in the numbers that draw them.
#[cfg(feature = "outdoors")]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) struct Shown {
    /// The coverage of the cloud model, which is not the share of the sky.
    pub(crate) coverage: f64,
    pub(crate) kind: f64,
    /// The clouds' own wind and travel, in metres.
    pub(crate) wind: [f64; 2],
    pub(crate) travel: [f64; 2],
    pub(crate) before: [f64; 2],
    pub(crate) age: f64,
    pub(crate) tower: Option<thrum_cloud_model::Tower>,
}

#[cfg(all(
    feature = "play",
    any(target_os = "macos", target_os = "ios", target_arch = "wasm32")
))]
impl crate::TestGame {
    /// Whether any scene of the game can have weather to draw.
    pub(crate) fn has_weather(&self) -> bool {
        self.authority
            .program
            .scenes_bring(std::any::TypeId::of::<Weather>())
            || self.authority.state.resources.get::<Weather>().is_some()
    }

    /// How much of the sky is covered, and by which kind of cloud. A scene with no weather is clear.
    pub(crate) fn sky_cover(&self) -> [f32; 2] {
        let weather = self.authority.state.resources.get::<Weather>();
        weather.map_or([0.0; 2], |weather| {
            let now = weather.now();
            [now.cover, now.kind].map(Num::float)
        })
    }
}

/// Give the weather of a scene that opens the world's air. A restored world starts with new air.
pub(crate) fn enter(state: &mut crate::runtime::State, rate: u32, restored: bool) {
    if restored {
        state.air = None;
    }
    if let Some(weather) = state.resources.get_mut::<Weather>() {
        let air = *state.air.get_or_insert_with(|| Air::new(rate));
        weather.join(air);
    }
}

/// Move the weather and its air one tick on. A predicted tick moves its own copy the same way.
pub(crate) fn step(resources: &mut crate::runtime::Resources) -> Option<Air> {
    let weather = resources.get_mut::<Weather>()?;
    weather.step();
    Some(weather.air)
}

#[cfg(test)]
mod tests;
