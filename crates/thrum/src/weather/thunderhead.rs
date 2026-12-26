//! A thunderhead that a rule calls up: where it stands, how far it has grown and where it rains.

use super::{Air, PARTS, Weather, in_rate, part};
use crate::{Data, Num, Seconds, Vec3, num, vec3};

/// How long a thunderhead stands once it has grown, and how long it takes to thin away.
const STANDS: Seconds = Seconds::lit(600.0);
const THINS: Seconds = Seconds::lit(300.0);
/// Its rain in mm an hour, and how far from its middle the rain begins to end and is gone, in metres.
const RAIN: f32 = 40.0;
const REACH: [f32; 2] = [1400.0, 2600.0];

/// The thunderhead that a rule called up, as it is now.
/// ```
/// use thrum::{Thunderhead, prelude::*};
/// let mut weather = Weather::fair();
/// assert!(weather.thunderhead().is_none());
/// weather.call_thunderhead(vec3(900, 0, 0), seconds(60));
/// let thunderhead: Thunderhead = weather.thunderhead().expect("one was called");
/// assert!(thunderhead.grown < 1);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thunderhead {
    /// The place on the ground under its middle. The height is zero.
    /// ```
    /// use thrum::prelude::*;
    /// let mut weather = Weather::fair();
    /// weather.call_thunderhead(vec3(900, 40, 0), seconds(60));
    /// assert_eq!(weather.thunderhead().expect("one was called").position.y, 0);
    /// ```
    pub position: Vec3,
    /// How far it has grown, from 0 to 1. It falls again as the cloud thins away.
    /// ```
    /// use thrum::prelude::*;
    /// let mut weather = Weather::fair();
    /// weather.call_thunderhead(vec3(900, 0, 0), seconds(60));
    /// assert_eq!(weather.thunderhead().expect("one was called").grown, 0);
    /// ```
    pub grown: Num,
}

/// What the world's air holds of a thunderhead. All else follows from how old the air is.
#[derive(Data, Copy)]
pub(super) struct Called {
    /// Its middle in the air that the clouds ride in, in `PARTS` of a metre.
    at: [i64; 2],
    /// The way the wind blew.
    heading: [Num; 2],
    /// The age of the air when it was called, in ticks.
    since: u64,
    over: Seconds,
}

impl Called {
    pub(super) fn at_rate(mut self, from: u32, to: u32) -> Self {
        self.since = in_rate(self.since, from, to);
        self
    }

    /// The same thunderhead in the world's air, over the same place, if a rule has only now called it
    /// up. One that has aged in the air of a weather that a rule kept is not the world's any more.
    pub(super) fn just_called(mut self, own: &Air, world: &Air) -> Option<Self> {
        if self.since != own.age {
            return None;
        }
        let place = self.place(own);
        self.at = [0, 1].map(|axis| place[axis].wrapping_sub(world.carried()[axis]));
        self.since = world.age;
        Some(self)
    }

    /// How far it has grown and how far it has thinned.
    fn life(&self, air: &Air) -> (Num, Num) {
        let past = |start: Seconds, over: Seconds| {
            let start = self.since + start.ticks(air.rate);
            let length = over.ticks(air.rate).max(1);
            Num::ratio(air.age.saturating_sub(start).min(length), length)
        };
        let thins = self.over + STANDS;
        (past(Seconds::ZERO, self.over), past(thins, THINS))
    }

    pub(super) fn is_gone(&self, air: &Air) -> bool {
        self.life(air).1 >= Num::ONE
    }

    /// Where the clouds' wind has carried it, in `PARTS` of a metre.
    fn place(&self, air: &Air) -> [i64; 2] {
        [0, 1].map(|axis| self.at[axis].wrapping_add(air.carried()[axis]))
    }

    fn now(&self, air: &Air) -> Thunderhead {
        let [x, z] = self.place(air).map(|parts| {
            Num::from(parts.div_euclid(PARTS))
                + Num::ratio(parts.rem_euclid(PARTS).unsigned_abs(), PARTS.unsigned_abs())
        });
        let (grown, thinned) = self.life(air);
        Thunderhead {
            position: vec3(x, 0, z),
            grown: grown * (Num::ONE - thinned),
        }
    }

    /// The cloud that a picture shows.
    #[cfg(feature = "outdoors")]
    pub(super) fn drawn(&self, air: &Air) -> thrum_cloud_model::Tower {
        let (grown, faded) = self.life(air);
        let [x, z] = self.heading.map(|axis| f64::from(axis.float()));
        let length = x.hypot(z);
        thrum_cloud_model::Tower {
            #[expect(
                clippy::cast_precision_loss,
                reason = "2^53 parts are 137 million kilometres"
            )]
            centre: self.at.map(|parts| parts as f64 / PARTS as f64),
            grown: f64::from(grown.float()).clamp(0.0, 1.0),
            faded: f64::from(faded.float()).clamp(0.0, 1.0),
            heading: [x / length, z / length],
        }
    }
}

impl Weather {
    /// Call up a thunderhead over a place: a cloud four kilometres high that grows there over a
    /// time, rides away on the clouds' wind, stands ten minutes and thins away in five. It is there
    /// in any weather, for every player, and under it it is dark and it rains. A closed deck hides the
    /// cloud and goes dark where it stands.
    ///
    /// The clouds' wind is twice the wind at the ground, so one that is to come overhead is called
    /// up against the wind. There is one at a time: while it is in the sky, calling another changes
    /// nothing, so a rule may say this every tick.
    /// ```
    /// use thrum::prelude::*;
    /// fn omen(mut weather: ResMut<Weather>) {
    ///     weather.call_thunderhead(vec3(-6000, 0, -3000), seconds(90));
    /// }
    /// ```
    pub fn call_thunderhead(&mut self, over: Vec3, grows: Seconds) {
        if self.air.tower.is_some() {
            return;
        }
        let carried = self.air.carried();
        let parts = |metres: Num| {
            let whole = metres.floor();
            i64::from(whole.to_i32()) * PARTS
                + i64::from(((metres - whole) * num(65_536.0)).round().to_i32())
        };
        let wind = self.wind_now().normalized_or_zero();
        let heading = if wind == Vec3::ZERO {
            [Num::ONE, Num::ZERO]
        } else {
            [wind.x, wind.z]
        };
        self.air.tower = Some(Called {
            at: [
                parts(over.x).wrapping_sub(carried[0]),
                parts(over.z).wrapping_sub(carried[1]),
            ],
            heading,
            since: self.air.age,
            over: grows,
        });
    }

    /// The thunderhead in the sky, if a rule called one up and it has not thinned away.
    /// ```
    /// use thrum::prelude::*;
    /// fn near(weather: Res<Weather>) -> bool {
    ///     weather.thunderhead().is_some_and(|cloud| cloud.position.length() < 4000)
    /// }
    /// ```
    pub fn thunderhead(&self) -> Option<Thunderhead> {
        self.air.tower.map(|called| called.now(&self.air))
    }

    /// How hard it rains at a place, in millimetres an hour: the weather's rain, and a
    /// thunderhead's under its middle once it has nearly grown.
    /// ```
    /// use thrum::prelude::*;
    /// fn soaked(weather: Res<Weather>, at: Vec3) -> bool { weather.rain_at(at) > 20 }
    /// ```
    pub fn rain_at(&self, point: Vec3) -> Num {
        let all = self.rain_now();
        let Some(cloud) = self.thunderhead() else {
            return all;
        };
        let away = vec3(point.x - cloud.position.x, 0, point.z - cloud.position.z).length();
        let [near, far] = REACH;
        let falls = part(cloud.grown, 0.7, 1.0) * (Num::ONE - part(away, near, far));
        all.max(falls * num(RAIN))
    }
}
