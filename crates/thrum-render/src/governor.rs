//! What a picture gives up to hold the display's rate, and when. All time and lifecycle
//! observations come from the host.
//!
//! The policy first asks what limits a frame ([`Limit`]). Only a frame that the graphics chip
//! holds up is made cheaper: a smaller or plainer picture does nothing for a slow processor, and
//! the wait for the display is nobody's work. Then the parts of the picture give way in an
//! [`Order`] the maker sets, each as far as it goes before the next. The size stops at two thirds
//! of the display's in each direction ([`LEAST_SHARE_PERCENT`]). When nothing is left to give and
//! pictures still miss refreshes, a fast display shows every second one, which is even.
//!
//! Quality gives way early, at the [`budget`](Governor::budget), so that a picture keeps a margin.
//! The rate does not: a game that uses its margin up and is still in time keeps the fast rate.

use std::time::Duration;

use crate::synthetic::RenderScale;

/// The wait before a step up.
const SHORTEST_WAIT: Duration = Duration::from_secs(1);
/// The longest one, after such steps have failed.
const LONGEST_WAIT: Duration = Duration::from_secs(64);
const PANIC_FRAMES: u8 = 3;
/// How many of the last 64 pictures of an untimed chip come late before quality gives way, where never
/// three in a row do. A chip at the edge of the refresh is late every third time, and a page only
/// learns of the times it was. One picture in ten is somebody else's.
const EDGE_FRAMES: u32 = 10;
const RECOVERY_FRAMES: u32 = 12;
/// How many of the last 128 pictures miss a refresh before every second refresh is given up. That
/// takes a quarter of a second when all of them do, and a second when every fourth does. Longer than
/// a step of quality, so that one stall never changes the rate.
const HALVE_FRAMES: u32 = 30;
/// The least of a display that is worth halving: its half is still 45 pictures a second.
const HALVED_FROM: Duration = Duration::from_micros(11_112);

/// The least share of the display's size, in each direction, that a governed picture is drawn at.
pub const LEAST_SHARE_PERCENT: u32 = 66;

/// Platform thermal pressure, independent of application or simulation time.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ThermalState {
    /// No platform pressure.
    #[default]
    Nominal,
    /// The platform advises reducing work.
    Fair,
    /// The platform reports high thermal pressure.
    Serious,
    /// The platform reports critical thermal pressure.
    Critical,
}

impl ThermalState {
    const fn minimum_tier(self) -> u8 {
        match self {
            Self::Nominal => 0,
            Self::Fair => 1,
            Self::Serious | Self::Critical => 2,
        }
    }
}

/// Display cadence and thermal pressure sampled by the platform.
#[derive(Clone, Copy, Debug)]
pub struct DisplayRecord {
    /// Nominal interval of the current display cadence.
    pub interval: Duration,
    /// Current platform thermal state.
    pub thermal: ThermalState,
}

/// The measurement that supplied a policy observation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TimingSource {
    /// Resolved pass timestamps and native segments.
    Gpu,
    /// Render-owner CPU duration on a platform without GPU timestamps.
    RenderCpu,
    /// Elapsed browser animation-frame interval.
    AnimationFrame,
    /// Display link ticks without a call to present, a render-side proxy.
    DisplayLink,
}

/// What one frame cost, by who had to do it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameCost {
    /// The graphics chip's time for the frame, or the interval that `source` measured instead.
    pub elapsed: Duration,
    /// The part of `elapsed` that grows with the size the picture is drawn at.
    pub scale_dependent: Duration,
    /// The longest any one thread of the program worked on the frame, without its waits for the
    /// display.
    pub processor: Duration,
    /// How much of `processor` was the world's rules.
    pub world: Duration,
    /// How many updates of the world `world` holds.
    pub updates: u32,
    /// Measurement used for `elapsed`.
    pub source: TimingSource,
}

/// What keeps frames from the display's rate, or leaves them no margin to it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Limit {
    /// Nothing does.
    #[default]
    Nothing,
    /// The graphics chip. This is the one limit that a plainer picture helps.
    Graphics,
    /// The processor, making pictures ready to draw.
    Pictures,
    /// The processor, running the world's rules.
    Rules,
    /// Pictures come late although the graphics chip and the processor both have time to spare:
    /// another program, or the system.
    Elsewhere,
}

impl Limit {
    /// The limit in a few words, for a person who reads a report.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Graphics => "the graphics chip",
            Self::Pictures => "the processor, making pictures ready",
            Self::Rules => "the processor, running the rules",
            Self::Elsewhere => "something outside the game",
        }
    }
}

/// A part of the picture that can give way.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GivesWay {
    /// The size the picture is drawn at, before it is rebuilt at the size it is shown.
    Size,
    /// How often the sky's light and the air are worked out again.
    Air,
    /// How many lamps have their shadows traced again for each picture.
    LampShadows,
    /// How soon light that bounces about the scene follows a change.
    BouncedLight,
    /// How finely contact shading and the light that bounces between near surfaces are gathered.
    Contact,
    /// Reflections of what the camera sees, and the second look at the scene that a lake's mirror
    /// takes: the controls whose names begin with [`MIRRORS`](Self::MIRRORS).
    Reflections,
    /// How finely water is worked out where nobody sees it: the scene's controls whose names begin
    /// with one of [`WATER`](Self::WATER).
    Water,
    /// What the scene's other effects name, such as how often clouds are worked out again.
    Effects,
    /// How many particles are thrown: the controls of the scene's effects whose names begin with
    /// [`PARTICLES`](Self::PARTICLES).
    Particles,
}

impl GivesWay {
    /// Every part, as [`Order::STANDARD`] has them.
    pub const ALL: [Self; 9] = [
        Self::Size,
        Self::Water,
        Self::Air,
        Self::LampShadows,
        Self::BouncedLight,
        Self::Contact,
        Self::Effects,
        Self::Particles,
        Self::Reflections,
    ];

    /// The part in a few words, for a person who reads a report.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Size => "size",
            Self::Air => "air",
            Self::LampShadows => "lamp shadows",
            Self::BouncedLight => "bounced light",
            Self::Contact => "contact shading",
            Self::Reflections => "reflections",
            Self::Water => "water",
            Self::Effects => "effects",
            Self::Particles => "particles",
        }
    }

    /// What the name of a control begins with that belongs to [`Self::Particles`].
    pub const PARTICLES: &'static str = "particles.";

    /// What the name of a control begins with that belongs to [`Self::Water`].
    pub const WATER: [&'static str; 2] = ["water.", "river."];
    /// What the name of a control begins with that belongs to [`Self::Reflections`].
    pub const MIRRORS: &'static str = "water.mirror_view_";

    /// The part that a control of the scene's own effects belongs to.
    pub(crate) fn of_effect(control: &str) -> Self {
        // A list of effects puts the place of each before the names of its controls.
        let own = control.rsplit('/').next().unwrap_or(control);
        if own.starts_with(Self::PARTICLES) {
            Self::Particles
        } else if own.starts_with(Self::MIRRORS) {
            Self::Reflections
        } else if Self::WATER.iter().any(|water| own.starts_with(water)) {
            Self::Water
        } else {
            Self::Effects
        }
    }
}

/// Which parts of a picture give way, first to last. A part that is not named never does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Order {
    parts: [Option<GivesWay>; GivesWay::ALL.len()],
}

impl Default for Order {
    fn default() -> Self {
        Self::STANDARD
    }
}

impl Order {
    /// What a player notices least goes first.
    pub const STANDARD: Self = Self::new(&GivesWay::ALL);

    /// Name the parts, first to last. A part named again is left where it was first.
    #[must_use]
    pub const fn new(parts: &[GivesWay]) -> Self {
        let mut order = Self {
            parts: [None; GivesWay::ALL.len()],
        };
        let mut held = 0;
        let mut at = 0;
        while at < parts.len() {
            let mut known = false;
            let mut before = 0;
            while before < at {
                known |= parts[before] as u8 == parts[at] as u8;
                before += 1;
            }
            if !known {
                order.parts[held] = Some(parts[at]);
                held += 1;
            }
            at += 1;
        }
        order
    }

    /// The parts, first to last.
    pub fn parts(self) -> impl Iterator<Item = GivesWay> {
        self.parts.into_iter().flatten()
    }

    fn holds(self, part: GivesWay) -> bool {
        self.parts().any(|held| held == part)
    }
}

/// Why committed quality last changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChangeReason {
    /// Initial recipe quality.
    Initial,
    /// Three consecutive observations exceeded the budget.
    OverBudget,
    /// The platform reported thermal pressure.
    Thermal,
    /// Sustained headroom permitted one quality step up.
    Recovery,
}

/// The policy's committed values.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QualityState {
    /// Prepared render scale.
    pub scale: RenderScale,
    /// The furthest any part but the size has given way, where zero is none and two is all it can.
    pub tier: u8,
    /// Pictures are shown on every this many refreshes of the display: one, or two when nothing
    /// is left to give.
    pub refreshes: u8,
    /// Reason for the last value change.
    pub reason: ChangeReason,
    /// What holds the frames up now.
    pub limit: Limit,
    /// How far each part has given way, in the order of [`GivesWay::ALL`].
    levels: [u8; GivesWay::ALL.len()],
}

impl QualityState {
    /// How far a part has given way. The size counts its steps down; every other part goes from
    /// zero, for none, to two.
    #[must_use]
    pub const fn level(&self, part: GivesWay) -> u8 {
        let mut at = 0;
        while at < self.levels.len() {
            if GivesWay::ALL[at] as u8 == part as u8 {
                return self.levels[at];
            }
            at += 1;
        }
        0
    }
}

/// A mark carried by a frame until its asynchronous sample resolves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SampleMark {
    revision: u64,
    held: bool,
}

impl SampleMark {
    /// This frame was encoded during a build or as its first new-generation frame.
    #[must_use]
    pub const fn held(self) -> bool {
        self.held
    }
}

/// How long to wait before a step up, which grows each time the last one did not hold.
struct Patience {
    wait: Duration,
    /// When the last step up was taken.
    up: Option<Duration>,
}

impl Patience {
    const fn new() -> Self {
        Self {
            wait: SHORTEST_WAIT,
            up: None,
        }
    }

    /// A step down. The step up before it failed if it held for no longer than `trial`.
    fn down(&mut self, now: Duration, trial: Duration) {
        let up = self.up.take();
        self.wait = if up.is_some_and(|up| now.saturating_sub(up) <= trial) {
            (self.wait * 2).min(LONGEST_WAIT)
        } else {
            SHORTEST_WAIT
        };
    }
}

/// One step of quality that can be given.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Rung {
    Size(RenderScale),
    Part(GivesWay, u8),
}

/// Governor over timestamped observations and generation hold marks.
pub struct Governor {
    order: Order,
    /// The parts of this scene that can give way at all.
    offered: Vec<GivesWay>,
    first: RenderScale,
    least: RenderScale,
    ladder: Vec<Rung>,
    /// How many rungs of the ladder are given.
    given: usize,
    /// The level every part but the size is held at while the device is hot.
    heat: u8,
    refreshes: u8,
    reason: ChangeReason,
    limit: Limit,
    /// The limit of the last frames, and how many in a row had it.
    lately: (Limit, u8),
    recovery_since: Duration,
    /// For the next step of quality up, and for the fast rate.
    quality: Patience,
    rate: Patience,
    /// When every second refresh was given up.
    halved: Duration,
    revision: u64,
    held: bool,
    last_order: Option<u64>,
    over: u8,
    /// Which of the last pictures the graphics chip held up, where only their lateness says so.
    edge: u64,
    headroom: u16,
    /// Which of the last pictures missed a refresh while something of the game held them up.
    late: u128,
    /// While every second refresh is shown: which of the last frames would have fitted one, drawn
    /// as small as the size may go.
    quick: u16,
    last: Option<FrameCost>,
    missed: u8,
    /// Whether a refresh has gone by without a picture since the last frame was observed.
    skipped: bool,
    source: Option<TimingSource>,
    display: DisplayRecord,
}

impl Governor {
    /// Start at one of the recipe's prepared render scales, with every part free to give way in
    /// the standard order.
    #[must_use]
    pub fn new(initial: RenderScale, display: DisplayRecord) -> Self {
        let mut governor = Self {
            order: Order::STANDARD,
            offered: GivesWay::ALL.to_vec(),
            first: initial,
            least: least_scale(100),
            ladder: Vec::new(),
            given: 0,
            heat: 0,
            refreshes: 1,
            reason: ChangeReason::Initial,
            limit: Limit::Nothing,
            lately: (Limit::Nothing, 0),
            recovery_since: Duration::ZERO,
            quality: Patience::new(),
            rate: Patience::new(),
            halved: Duration::ZERO,
            revision: 0,
            held: false,
            last_order: None,
            over: 0,
            edge: 0,
            headroom: 0,
            late: 0,
            quick: 0,
            last: None,
            missed: 0,
            skipped: false,
            source: None,
            display,
        };
        governor.build();
        governor.given = governor
            .ladder
            .iter()
            .position(|rung| *rung == Rung::Size(initial))
            .map_or(0, |at| at + 1);
        governor
    }

    /// Give way in this order, among the parts this scene offers.
    #[must_use]
    pub fn with_order(mut self, order: Order, offered: &[GivesWay]) -> Self {
        self.order = order;
        self.offered = offered.to_vec();
        self.rebuild();
        self
    }

    /// The parts the prepared scene can now give. What has been given stays given.
    pub(crate) fn offer(&mut self, offered: &[GivesWay]) {
        if self.offered != offered {
            self.offered = offered.to_vec();
            self.rebuild();
        }
    }

    /// The picture is shown at this share of the display's size in each direction, so its size may
    /// go down to what [`LEAST_SHARE_PERCENT`] leaves.
    pub fn shown_at(&mut self, output_percent: u32) {
        let least = least_scale(output_percent);
        if self.least != least {
            self.least = least;
            self.rebuild();
        }
    }

    fn rebuild(&mut self) {
        let before = self.state();
        self.build();
        // Go as far down the new ladder as the old one had gone.
        self.given = 0;
        while self.given < self.ladder.len() {
            let taken = match self.ladder[self.given] {
                Rung::Size(scale) => scale.percent() >= before.scale.percent(),
                Rung::Part(part, level) => level <= before.level(part),
            };
            if !taken {
                break;
            }
            self.given += 1;
        }
    }

    fn build(&mut self) {
        let sizes = |scale: &RenderScale| {
            *scale != RenderScale::Native
                && scale.percent() >= self.least.percent().min(self.first.percent())
        };
        self.ladder = self
            .order
            .parts()
            .filter(|part| self.offered.contains(part))
            .flat_map(|part| match part {
                GivesWay::Size => RenderScale::STEPS
                    .into_iter()
                    .filter(sizes)
                    .map(Rung::Size)
                    .collect::<Vec<_>>(),
                part => vec![Rung::Part(part, 1), Rung::Part(part, 2)],
            })
            .collect();
    }

    /// The longest a frame may take and keep a margin to the refresh it is meant for.
    #[must_use]
    pub fn budget(&self) -> Duration {
        self.interval().mul_f64(0.85)
    }

    /// What a picture on a page that cannot time the graphics chip cost, from how long it stayed up,
    /// how long the page worked in that time and, when it is known, how long after its submission
    /// the chip had finished it. A picture finished well within the refresh by a page with time to
    /// spare was held up by neither, however long it stayed: the display turned slower, or something
    /// outside the page did. It then counts for as many refreshes as it needed.
    #[must_use]
    pub fn animation_frame(
        &self,
        stayed: Duration,
        page: Duration,
        finished: Option<Duration>,
    ) -> FrameCost {
        let one = self.display.interval;
        let elapsed = match finished.filter(|&chip| chip.max(page) <= self.budget()) {
            Some(chip) if chip <= one => stayed.min(one),
            Some(_) => stayed.min(self.interval()),
            None => stayed,
        };
        FrameCost {
            elapsed,
            scale_dependent: Duration::ZERO,
            processor: page,
            world: Duration::ZERO,
            updates: 0,
            source: TimingSource::AnimationFrame,
        }
    }

    /// The time between two pictures that the policy works to.
    fn interval(&self) -> Duration {
        self.display.interval * u32::from(self.refreshes)
    }

    /// Committed choices.
    #[must_use]
    pub fn state(&self) -> QualityState {
        let given = &self.ladder[..self.given];
        let scale = given
            .iter()
            .rev()
            .find_map(|rung| match rung {
                Rung::Size(scale) => Some(*scale),
                Rung::Part(..) => None,
            })
            .unwrap_or_else(|| {
                // An order that keeps the size keeps the one it began with.
                if self.order.holds(GivesWay::Size) && self.offered.contains(&GivesWay::Size) {
                    RenderScale::Native
                } else {
                    self.first
                }
            });
        let levels = GivesWay::ALL.map(|part| {
            if part == GivesWay::Size {
                return scale as u8;
            }
            let given = given
                .iter()
                .filter(|rung| matches!(rung, Rung::Part(of, _) if *of == part));
            let given = u8::try_from(given.count()).unwrap_or(u8::MAX);
            if self.order.holds(part) && self.offered.contains(&part) {
                given.max(self.heat)
            } else {
                given
            }
        });
        QualityState {
            scale,
            tier: GivesWay::ALL
                .iter()
                .zip(levels)
                .filter(|(part, _)| **part != GivesWay::Size)
                .map(|(_, level)| level)
                .max()
                .unwrap_or(0),
            refreshes: self.refreshes,
            reason: self.reason,
            limit: self.limit,
            levels,
        }
    }

    /// The order in which parts give way.
    #[must_use]
    pub const fn order(&self) -> Order {
        self.order
    }

    /// Whether every part that may give way has given all it can.
    #[must_use]
    pub fn spent(&self) -> bool {
        self.given == self.ladder.len()
    }

    /// Last admitted measurement source.
    #[must_use]
    pub const fn source(&self) -> Option<TimingSource> {
        self.source
    }

    #[cfg(all(test, target_os = "macos"))]
    pub(crate) const fn last_observed_order(&self) -> Option<u64> {
        self.last_order
    }

    /// Mark an encoded frame or a display observation with the current policy revision.
    #[must_use]
    pub const fn mark(&self) -> SampleMark {
        SampleMark {
            revision: self.revision,
            held: self.held,
        }
    }

    /// Update platform facts and the generation boundary before accepting observations.
    /// The first frame after a switch is marked held by the host.
    pub fn boundary(&mut self, now: Duration, display: DisplayRecord, held: bool) {
        let interval = self.display.interval;
        // Ignore display timestamp quantization. A new refresh invalidates
        // conclusions drawn against the previous budget.
        let refresh_changed = display.interval.abs_diff(interval) > interval.mul_f64(0.01);
        self.display = display;
        if refresh_changed {
            self.refreshes = 1;
            self.quality = Patience::new();
            // What the fast rate has taught stays. A display link passes through the slow rate on
            // its way back to the fast one, and that would count as another display each time.
        }
        if self.held != held || refresh_changed {
            self.held = held;
            self.clear_window(now);
        }
    }

    /// Admit one resolved frame or animation interval from the current policy revision.
    /// Returns whether the observation was admitted.
    pub fn observe(&mut self, order: u64, mark: SampleMark, cost: FrameCost) -> bool {
        if !self.admits(mark) || self.last_order.is_some_and(|last| order <= last) {
            return false;
        }
        if self.last_order.is_some_and(|last| order != last + 1) {
            self.over = 0;
            self.headroom = 0;
            self.quick = 0;
        }
        self.last_order = Some(order);
        self.source = Some(cost.source);
        let interval = self.interval();
        let budget = self.budget();
        // Nothing the graphics chip saves below the processor's own time is ever seen.
        let allowed = budget.max(cost.processor);
        let busy = cost.processor > budget;
        let (over, under) = match cost.source {
            // A normally paced RAF is one full display interval, including idle. A long one is the
            // graphics chip's only when the page's own work would have fitted.
            TimingSource::AnimationFrame => (
                !busy && cost.elapsed > interval.mul_f64(1.25),
                busy || cost.elapsed <= interval.mul_f64(1.10),
            ),
            // The graphics chip was not timed, so only missed refreshes can speak against it.
            TimingSource::RenderCpu | TimingSource::DisplayLink => (false, true),
            TimingSource::Gpu => (
                cost.elapsed > allowed,
                self.projected(&cost) <= allowed.mul_f64(0.93),
            ),
        };
        let limit = if over {
            Limit::Graphics
        } else if busy && cost.world * 2 > cost.processor {
            Limit::Rules
        } else if busy {
            Limit::Pictures
        } else {
            Limit::Nothing
        };
        self.see(limit);
        self.over = if over { self.over.saturating_add(1) } else { 0 };
        let untimed = over && cost.source == TimingSource::AnimationFrame;
        self.edge = (self.edge << 1) | u64::from(untimed);
        if self.edge.count_ones() >= EDGE_FRAMES {
            self.limit = Limit::Graphics;
        }
        self.headroom = (self.headroom << 1) | u16::from(under);
        // A picture that something else held up is not the game's to make even.
        let late = limit != Limit::Nothing && (self.skipped || self.misses(&cost));
        self.late = (self.late << 1) | u128::from(late);
        self.skipped = false;
        self.quick = (self.quick << 1) | u16::from(self.fits_one(&cost));
        self.last = Some(cost);
        true
    }

    /// Whether the frame alone took longer than one refresh.
    fn misses(&self, cost: &FrameCost) -> bool {
        let one = self.display.interval;
        let elapsed = match cost.source {
            TimingSource::AnimationFrame => one.mul_f64(1.25),
            _ => one,
        };
        cost.processor > one || cost.elapsed > elapsed
    }

    /// Whether a frame that stays for two refreshes would have been ready for each of them, drawn as
    /// small as the size may go.
    fn fits_one(&self, cost: &FrameCost) -> bool {
        // Two refreshes can hold more updates of the world than one would.
        let updates = cost.updates.max(1);
        let borne = cost.world * updates.div_ceil(u32::from(self.refreshes)) / updates;
        let processor = cost.processor.saturating_sub(cost.world) + borne;
        let graphics = match cost.source {
            // The chip was not timed, so only trying tells.
            TimingSource::RenderCpu | TimingSource::DisplayLink => Duration::ZERO,
            TimingSource::Gpu | TimingSource::AnimationFrame => {
                self.at_scale(cost, self.smallest())
            }
        };
        processor.max(graphics) <= self.display.interval
    }

    /// The graphics chip's time for this frame, had it been drawn at another size.
    fn at_scale(&self, cost: &FrameCost, scale: RenderScale) -> Duration {
        // Only passes sized to the subrectangle spend its pixels.
        let pixels = cost.scale_dependent.min(cost.elapsed);
        let share = f64::from(scale.percent()) / f64::from(self.state().scale.percent());
        cost.elapsed.saturating_sub(pixels) + pixels.mul_f64(share.powi(2))
    }

    /// The smallest the picture may be drawn.
    fn smallest(&self) -> RenderScale {
        self.ladder
            .iter()
            .filter_map(|rung| match rung {
                Rung::Size(scale) => Some(*scale),
                Rung::Part(..) => None,
            })
            .next_back()
            .unwrap_or_else(|| self.state().scale)
    }

    /// What a frame would cost with the last step given back.
    fn projected(&self, cost: &FrameCost) -> Duration {
        match self.given.checked_sub(1).map(|last| self.ladder[last]) {
            Some(Rung::Size(scale)) => {
                let above = RenderScale::STEPS[(scale as usize).saturating_sub(1)];
                self.at_scale(cost, above)
            }
            _ => cost.elapsed,
        }
    }

    /// Believe a limit once three frames in a row have had it.
    fn see(&mut self, limit: Limit) {
        if self.lately.0 == limit {
            self.lately.1 = self.lately.1.saturating_add(1);
        } else {
            self.lately = (limit, 1);
        }
        if self.lately.1 >= PANIC_FRAMES {
            self.limit = limit;
        }
    }

    /// Admit a count of consecutive display-link ticks without a present.
    /// Zero means the preceding opportunity called present.
    pub fn observe_missed(&mut self, mark: SampleMark, count: u64, presented: bool) {
        if self.admits(mark) {
            if presented {
                self.missed = 0;
            }
            self.missed = self
                .missed
                .saturating_add(u8::try_from(count).unwrap_or(u8::MAX));
            if count != 0 {
                self.headroom <<= 1;
                self.skipped = true;
            }
        }
    }

    pub(crate) fn interrupt_display_observations(&mut self, mark: SampleMark) {
        if self.admits(mark) {
            self.missed = 0;
            self.headroom = 0;
            self.skipped = true;
        }
    }

    /// Commit at most one prepared step for the coming frame.
    pub fn commit(&mut self, now: Duration) -> bool {
        if self.held || self.display.interval.is_zero() {
            return false;
        }
        let missing = self.missed >= PANIC_FRAMES;
        // Missed refreshes point at the graphics chip only where nothing timed it and the
        // processor had time to spare.
        let untimed = !matches!(self.source, Some(TimingSource::Gpu));
        let processor = matches!(self.limit, Limit::Pictures | Limit::Rules);
        if missing && !untimed && self.lately.0 == Limit::Nothing && self.lately.1 >= PANIC_FRAMES {
            self.limit = Limit::Elsewhere;
        }
        let inferred = missing && untimed && !processor;
        if inferred {
            self.limit = Limit::Graphics;
            self.source = Some(TimingSource::DisplayLink);
        }
        let floor = self.display.thermal.minimum_tier();
        let before = self.state();
        let hot = self.heat < floor
            && self
                .ladder
                .iter()
                .any(|rung| matches!(rung, Rung::Part(..)));
        let reason = if hot {
            self.heat += 1;
            ChangeReason::Thermal
        } else if (self.over >= PANIC_FRAMES || self.edge.count_ones() >= EDGE_FRAMES || inferred)
            && !self.spent()
        {
            self.give(before);
            self.quality.down(now, self.quality.wait * 4);
            ChangeReason::OverBudget
        } else if self.halves() {
            self.refreshes = 2;
            self.halved = now;
            // At the edge of the refresh it can take a while to fail.
            self.rate.down(now, LONGEST_WAIT);
            self.quality = Patience::new();
            ChangeReason::OverBudget
        } else if self.refreshes > 1
            && self.quick.count_ones() >= RECOVERY_FRAMES
            && self.missed == 0
            && now.saturating_sub(self.halved) >= self.rate.wait
        {
            self.refreshes = 1;
            self.fit_size();
            self.rate.up = Some(now);
            ChangeReason::Recovery
        } else if self.headroom.count_ones() >= RECOVERY_FRAMES
            && self.missed == 0
            && now.saturating_sub(self.recovery_since) >= self.quality.wait
        {
            if !self.recover(floor, before) {
                return false;
            }
            self.quality.up = Some(now);
            ChangeReason::Recovery
        } else {
            return false;
        };
        self.reason = reason;
        self.clear_window(now);
        true
    }

    /// Give the size that fits a refresh at once, instead of after three late frames a step.
    fn fit_size(&mut self) {
        // Only a timed chip says what a size would save.
        let Some(cost) = self.last.filter(|cost| cost.source == TimingSource::Gpu) else {
            return;
        };
        let budget = self.budget();
        while !self.spent()
            && matches!(self.ladder[self.given], Rung::Size(_))
            && self.at_scale(&cost, self.state().scale) > budget
        {
            self.given += 1;
        }
    }

    /// Give the next steps until the picture changes: heat can have taken one already.
    fn give(&mut self, before: QualityState) {
        while !self.spent() {
            self.given += 1;
            if self.state().levels != before.levels {
                break;
            }
        }
    }

    /// Whether a fast display should now show every second refresh: nothing is left that would
    /// help, and pictures miss their refreshes.
    fn halves(&self) -> bool {
        let stuck = match self.limit {
            Limit::Graphics => self.spent(),
            Limit::Pictures | Limit::Rules => true,
            Limit::Nothing | Limit::Elsewhere => false,
        };
        stuck
            && self.late.count_ones() >= HALVE_FRAMES
            && self.refreshes == 1
            && self.display.interval < HALVED_FROM
    }

    /// Take the last step back, and say whether there was one.
    fn recover(&mut self, floor: u8, before: QualityState) -> bool {
        if self.heat > floor {
            self.heat -= 1;
        } else if self.given > 0 {
            while self.given > 0 {
                self.given -= 1;
                if self.state().levels != before.levels {
                    break;
                }
            }
        } else {
            return false;
        }
        true
    }

    fn admits(&self, mark: SampleMark) -> bool {
        !self.held
            && !mark.held
            && mark.revision == self.revision
            && !self.display.interval.is_zero()
    }

    fn clear_window(&mut self, now: Duration) {
        self.revision = self.revision.wrapping_add(1);
        self.over = 0;
        self.edge = 0;
        self.headroom = 0;
        self.late = 0;
        self.quick = 0;
        self.last = None;
        self.last_order = None;
        self.missed = 0;
        self.skipped = false;
        self.lately = (self.limit, 0);
        self.recovery_since = now;
    }
}

/// Whether a picture shown at this share of the display's size is always drawn at the size it is
/// shown, because there is nothing smaller left to draw it at.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn always_whole(output: RenderScale) -> bool {
    least_scale(output.percent()) == RenderScale::Native
}

/// The smallest prepared size of a picture that is shown at `output_percent` of the display's.
fn least_scale(output_percent: u32) -> RenderScale {
    RenderScale::STEPS
        .into_iter()
        .rev()
        .find(|step| step.percent() * output_percent >= LEAST_SHARE_PERCENT * 100)
        .unwrap_or(RenderScale::Native)
}

#[cfg(test)]
mod tests {
    use super::GivesWay;

    #[test]
    fn a_control_gives_way_with_its_part_wherever_its_effect_stands() {
        for (control, part) in [
            ("particles.thrown", GivesWay::Particles),
            ("water.reflection_steps", GivesWay::Water),
            ("river.flow_band_cadence", GivesWay::Water),
            ("water.mirror_view_count", GivesWay::Reflections),
            ("clouds.rays", GivesWay::Effects),
        ] {
            for place in ["", "0/", "2/1/"] {
                assert_eq!(GivesWay::of_effect(&format!("{place}{control}")), part);
            }
        }
    }
}
