//! One world schedule for the near streak, first splash and ring. No
//! state is advanced by a view. Only the set of cells visited and the
//! handover weights depend on who is looking.
use crate::{
    DropHistory, DropPhases, DropScratch, DropSurface, FallingDrop, Impact, RainRegion, RainTiles,
    Receiver, ShelterGrid, StreamCursor,
};
use thrum_water_model::RainBands;

/// Read-only inputs to the drop schedule. Both per-tile rain and a game
/// with uniform rain and several independent catchments can supply them.
/// The physical stores and their clocks stay with the producer.
pub trait RainReceivers: Send {
    /// One committed field, held for the duration of a view.
    fn field(&self) -> ReceiverField<'_>;

    /// Highest ground cell centre in metres, checked at preparation.
    fn highest_bed(&self) -> f64;

    /// The surface present at the crossing time, or the latest surface
    /// for the preview of a drop still in flight.
    fn surface_at(&self, point: [f64; 2], time: f64) -> Option<DropSurface>;

    /// A rigid receiver supplies only its own solid surfaces. A miss
    /// belongs to the world schedule. There are no rings on this grid.
    fn shelter_only(&self) -> bool {
        false
    }

    /// Rigid receivers above this domain, in stable order. Their local
    /// grids are immutable while the prepared view is in use.
    fn moving(&self) -> &[crate::MovingReceiver] {
        &[]
    }
}

/// The two grids and their publication identity. Grid layout and shelter
/// geometry are fixed for the life of the prepared view.
#[derive(Clone, Copy)]
pub struct ReceiverField<'a> {
    /// Precipitation grid, covering the receiver grid.
    pub weather: RainRegion,
    /// Detailed contact grid, x fastest.
    pub region: RainRegion,
    /// Solid and partially transmitting geometry.
    pub shelters: &'a ShelterGrid,
    /// One exposed fraction per receiver.
    pub exposures: &'a [f64],
    /// Rate and flight history, in world seconds.
    pub history: &'a DropHistory,
    /// Identifies changes to the uploaded field.
    pub cursor: StreamCursor,
}

impl RainReceivers for RainTiles {
    fn highest_bed(&self) -> f64 {
        self.terrain()
            .ground
            .iter()
            .map(|p| p.bed)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    fn field(&self) -> ReceiverField<'_> {
        ReceiverField {
            weather: self.terrain().weather,
            region: self.terrain().region,
            shelters: &self.terrain().shelters,
            exposures: self.exposures(),
            history: self.history(),
            cursor: self.cursor(),
        }
    }

    fn surface_at(&self, point: [f64; 2], time: f64) -> Option<DropSurface> {
        self.surface_at(point, time)
    }
}

/// Local detail budget. It controls only presentation, never the number
/// of drops counted by weather, stores or physical water queries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RainImpacts {
    /// Periodic rings only.
    Off,
    /// Eight individually resolved arrivals per square metre per second.
    Low,
    /// Twenty-four arrivals.
    Medium,
    /// Sixty-four arrivals.
    #[default]
    High,
    /// One hundred and twenty-eight arrivals.
    Ultra,
}

impl RainImpacts {
    /// Arrival ceiling in drops per horizontal square metre per world second.
    pub fn ceiling(self) -> f64 {
        match self {
            Self::Off => 0.0,
            Self::Low => 8.0,
            Self::Medium => 24.0,
            Self::High => 64.0,
            Self::Ultra => 128.0,
        }
    }

    /// The two rates sum to the original rate at every handover point.
    pub fn rates(self, arrivals: f64, near: f64) -> [f64; 2] {
        let total = arrivals.max(0.0);
        let coupled = total.min(self.ceiling()) * near.clamp(0.0, 1.0);
        [coupled, total - coupled]
    }
}

/// World-aligned 512² near patch. The snapped origin indexes samples but
/// never relocates drops. Both the generator and the water shader use this
/// same radial transition in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RainWindow {
    /// World x/z at the patch centre.
    pub centre: [f64; 2],
    /// Constant height of the entry plane in the physical region.
    pub top: f64,
    /// Lower bound on contact heights in the region.
    pub bottom: f64,
}

impl RainWindow {
    /// Metres across one near-field cascade.
    pub const SIDE: f64 = RainBands::NEAR_SIDE;
    /// Coupled through this radius.
    pub const INNER: f64 = 2.15;
    /// Back to periodic bands at this radius.
    pub const OUTER: f64 = 3.10;

    /// Include the viewer's feet and up to five metres ahead. Look
    /// direction is the world-space unit view vector.
    pub fn new(eye: [f64; 3], direction: [f64; 3], top: f64, bottom: f64) -> Self {
        let texel = Self::SIDE / 512.0;
        let centre = [0, 2].map(|i| ((eye[i] + 2.0 * direction[i]) / texel).round() * texel);
        Self {
            centre,
            top,
            bottom,
        }
    }

    /// Lower corner in metres.
    pub fn origin(self) -> [f64; 2] {
        self.centre.map(|a| a - 0.5 * Self::SIDE)
    }

    /// Share of the trackable arrival rate carried on the near patch.
    pub fn weight(self, point: [f64; 2]) -> f64 {
        let r = (point[0] - self.centre[0]).hypot(point[1] - self.centre[1]);
        let t = ((r - Self::INNER) / (Self::OUTER - Self::INNER)).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

/// A visible record. Both consumers retain this exact world position and age.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScheduledImpact {
    /// The resolved receiver, normal, time and location.
    pub impact: Impact,
    /// Visible portions of the same drop at the presentation instant.
    pub phases: DropPhases,
    /// Near share in the radial transition.
    pub weight: f64,
    /// Suppress all lake phases when a moving surface intercepted this path.
    pub intercepted: bool,
}

/// Reusable scratch space for one view.
#[derive(Default)]
pub struct ImpactSchedule {
    scratch: DropScratch,
    speeds: Vec<f64>,
    visible: Vec<ScheduledImpact>,
    crossing: crate::moving::InterceptionScratch,
}

// SplitMix64, with signed cell coordinates and time bins interpreted as
// their bit patterns. The stream within a lattice point is fixed and is
// independent of traversal order and material or quality choices.
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}
fn uniform(key: u64, n: u64) -> f64 {
    (mix(key.wrapping_add(n.wrapping_mul(0x9e37_79b9_7f4a_7c15))) >> 11) as f64
        * (1.0 / 9_007_199_254_740_992.0)
}
fn key(seed: u64, coordinate: i64) -> u64 {
    mix(seed ^ u64::from_le_bytes(coordinate.to_le_bytes()))
}

const HZ: f64 = 8.0;
const LIFE: f64 = 1.0;

// The drop can only meet the receiver after descending through its
// ceiling. Velocity extrema bound all wind bends, including the preview
// beyond the current tick. This is a rejection test, never a hit test.
struct Sweep {
    min: [f64; 2],
    max: [f64; 2],
}

impl Sweep {
    fn new(history: &DropHistory) -> Self {
        let mut sweep = Self {
            min: [f64::INFINITY; 2],
            max: [f64::NEG_INFINITY; 2],
        };
        for field in history.pages() {
            for (i, v) in field.drift_velocity().into_iter().enumerate() {
                sweep.min[i] = sweep.min[i].min(v);
                sweep.max[i] = sweep.max[i].max(v);
            }
        }
        sweep
    }

    fn misses(&self, drop: FallingDrop, grid: &ShelterGrid, bottom: f64) -> bool {
        let first = (drop.start[1] - grid.ceiling()).max(0.) / drop.fall;
        let last = (drop.start[1] - bottom) / drop.fall;
        let edge = |i: usize, v: f64, lo: bool| {
            drop.start[i * 2] + v * if (v >= 0.) == lo { first } else { last }
        };
        grid.misses(
            [edge(0, self.min[0], true), 0., edge(1, self.min[1], true)],
            [edge(0, self.max[0], false), 0., edge(1, self.max[1], false)],
            1e-8,
        )
    }
}

struct View<'a> {
    tiles: &'a dyn RainReceivers,
    field: ReceiverField<'a>,
    bands: &'a RainBands,
    quality: RainImpacts,
    window: RainWindow,
    now: f64,
    shutter: f64,
    peak: f64,
    slots: u32,
    speeds: &'a [f64],
    mean_speed: f64,
    sweep: Option<Sweep>,
    oldest: f64,
}

impl ImpactSchedule {
    /// Regenerate the contact set at the display time. All clocks refer
    /// to world seconds, including the camera's shutter interval.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "bounded integer bins and slot counts over the two-second history"
    )]
    pub fn evaluate(
        &mut self,
        tiles: &dyn RainReceivers,
        bands: &RainBands,
        quality: RainImpacts,
        window: RainWindow,
        now: f64,
        shutter: f64,
    ) -> &[ScheduledImpact] {
        self.visible.clear();
        let field = tiles.field();
        let history = field.history;
        let Some(first) = history.start() else {
            return &self.visible;
        };
        if quality == RainImpacts::Off
            || !now.is_finite()
            || now < first
            || now > history.end().unwrap_or(first) + history.step()
            || !window.top.is_finite()
            || !window.bottom.is_finite()
            || window.bottom >= window.top
            || !window.centre.iter().all(|v| v.is_finite())
        {
            return &self.visible;
        }
        // The slowest retained page bounds the release search. Only the
        // page at release sets a class's fall speed. In particular, a
        // heaving deck must not move any splash already on the planks.
        self.speeds.clear();
        let mut mean = 0.0;
        let mut minimum = f64::INFINITY;
        for class in &bands.table().classes {
            let v = crate::Raindrop {
                diameter: class.diameter,
            }
            .speed();
            if v <= 0.0 {
                return &self.visible;
            }
            self.speeds.push(v);
            minimum = minimum.min(v);
            mean += class.share * v;
        }
        let fall = history
            .pages()
            .map(|p| -p.cells()[0].velocity[1])
            .fold(f64::INFINITY, f64::min);
        let slowest = minimum * (fall / mean);
        let flight = (window.top - window.bottom) / slowest;
        let peak = history
            .pages()
            .map(crate::RainField::peak)
            .fold(0.0, f64::max);
        if peak <= 0.0 {
            return &self.visible;
        }
        let count = bands.profile().count;
        let slots = (count / HZ).ceil().clamp(1.0, 256.0) as u32;
        // Only a partially transmitting crown can turn a rate above the
        // view ceiling into sparse throughfall. With solid geometry we
        // can reject those candidates before tracing their trajectories.
        let rate = count * bands.table().scheduled_share(peak);
        let peak = if field.shelters.has_partial() {
            rate
        } else {
            rate.min(quality.ceiling())
        };
        let sweep = tiles.shelter_only().then(|| Sweep::new(history));
        let oldest = now
            - if sweep.is_some() {
                Impact::SPLASH_LIFE
            } else {
                LIFE
            };
        let view = View {
            oldest,
            sweep,
            tiles,
            field,
            bands,
            quality,
            window,
            now,
            shutter,
            speeds: &self.speeds,
            mean_speed: mean,
            slots,
            peak,
        };
        let from = ((oldest - flight).max(first) * HZ).floor() as i64;
        let to = (now * HZ).floor() as i64;
        for bin in from..=to {
            let at = bin as f64 / HZ;
            let start = at.max(first);
            let stop = (at + 1.0 / HZ + flight).min(now);
            let Some(drift) = history.drift(start) else {
                continue;
            };
            // Each cell is defined before any camera crop. Bound the set
            // of world anchors that can reach the patch during this bin.
            let (lo, hi) = bounds(history, oldest.max(start), stop, drift);
            let cell = |i: usize, edge: f64, offset: f64| {
                (window.centre[i] + edge - offset).floor() as i64
            };
            let range =
                |i: usize| cell(i, -RainWindow::OUTER, hi[i])..=cell(i, RainWindow::OUTER, lo[i]);
            let bin_key = key(bands.profile().seed, bin);
            for z in range(1) {
                let row_key = key(bin_key, z);
                for x in range(0) {
                    let cell_key = key(row_key, x);
                    for slot in 0..slots {
                        let h = mix(cell_key.wrapping_add(u64::from(slot)));
                        let u = uniform(h, 1);
                        if u * f64::from(slots) * HZ >= view.peak {
                            continue;
                        }
                        let time = at + uniform(h, 2) / HZ;
                        if time < first || time > now {
                            continue;
                        }
                        let anchor = [x as f64 + uniform(h, 3), z as f64 + uniform(h, 4)];
                        // At any eligible instant the head or point of
                        // contact lies in this swept box. Exclude only
                        // boxes wholly outside the radial transition.
                        let [a, b] = [0, 1].map(|i| {
                            let d = window.centre[i] - anchor[i];
                            (lo[i] - d).max(d - hi[i]).max(0.0)
                        });
                        if a * a + b * b > (RainWindow::OUTER + 1e-8).powi(2) {
                            continue;
                        }
                        if let Some(record) =
                            view.candidate(&mut self.scratch, anchor, drift, time, h, u)
                        {
                            self.visible.push(record);
                        }
                    }
                }
            }
        }
        self.crossing.mask(
            tiles.moving(),
            history,
            &mut self.visible,
            &mut self.scratch,
        );
        &self.visible
    }
}

fn bounds(history: &DropHistory, from: f64, until: f64, drift: [f64; 2]) -> ([f64; 2], [f64; 2]) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    let mut t = until;
    while let Some(w) = history.drift(t) {
        for i in 0..2 {
            lo[i] = lo[i].min(w[i] - drift[i]);
            hi[i] = hi[i].max(w[i] - drift[i]);
        }
        if t <= from {
            break;
        }
        let next = history.previous_change(t).unwrap_or(from).max(from);
        if next >= t {
            break;
        }
        t = next;
    }
    (lo, hi)
}

impl View<'_> {
    fn candidate(
        &self,
        scratch: &mut DropScratch,
        anchor: [f64; 2],
        origin: [f64; 2],
        time: f64,
        h: u64,
        u: f64,
    ) -> Option<ScheduledImpact> {
        let history = self.field.history;
        let table = self.bands.table();
        let mut pick = uniform(h, 5);
        let class = table
            .classes
            .iter()
            .position(|c| {
                pick -= c.share;
                pick < 0.0
            })
            .unwrap_or(table.classes.len() - 1);
        let fall = self.speeds[class] * (history.fall_at(time)? / self.mean_speed);
        if time + (self.window.top - self.window.bottom) / fall < self.oldest {
            return None;
        }
        let release = history.drift(time)?;
        let drop = FallingDrop {
            start: [
                anchor[0] + release[0] - origin[0],
                self.window.top,
                anchor[1] + release[1] - origin[1],
            ],
            time,
            fall,
            class,
            birth: u,
            shelter: uniform(h, 6),
        };
        if self
            .sweep
            .as_ref()
            .is_some_and(|s| s.misses(drop, self.field.shelters, self.window.bottom))
        {
            return None;
        }
        let base = |p, time| {
            self.tiles.surface_at(p, time).or(Some(DropSurface {
                height: self.window.bottom,
                normal: [0.0, 1.0, 0.0],
                receiver: Receiver::Ground,
            }))
        };
        let impact = drop.trace_from(history, release, self.field.shelters, scratch, base)?;
        if self.sweep.is_some() && !matches!(impact.receiver, Receiver::Shelter(_)) {
            return None;
        }
        let xz = [impact.point[0], impact.point[2]];
        let weather = if impact.time >= history.end()? {
            history.latest()?.at(xz)?
        } else {
            history.sample(impact.time, xz)?
        };
        let rate = self.bands.profile().count * table.scheduled_share(weather.flux);
        // A partial crown thins the same candidates. Cap the *surviving*
        // rate, so sparse throughfall is still fully coupled in a storm.
        let admitted =
            rate.min(self.quality.ceiling() / impact.arrival_share.max(f64::MIN_POSITIVE));
        if drop.birth * f64::from(self.slots) * HZ >= admitted {
            return None;
        }
        let phases = impact.phases(history, self.now, self.shutter);
        if phases == DropPhases::default() {
            return None;
        }
        let at = phases.streak.map_or(xz, |[head, _]| [head[0], head[2]]);
        let weight = self.window.weight(at);
        (weight > 0.0).then_some(ScheduledImpact {
            impact,
            phases,
            weight,
            intercepted: false,
        })
    }
}
