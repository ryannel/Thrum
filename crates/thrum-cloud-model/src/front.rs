//! A finite line of convective cells. The sounding and cold pool are prescribed.
//! Integrate buoyant ascent in height once, then evaluate the resulting trajectories
//! at the committed weather time. There is no view-dependent simulation or GPU readback.
mod ascent;
mod cirrus;
mod deck;
mod haze;
mod ice;
mod mixed;
mod outflow;

pub use cirrus::{Cirrus, IceFeed, IcePlume};
pub use deck::{Deck, Inversion, Marine, Overrun, Ridge, RidgeLayer};
pub use ice::IceSpread;
pub use mixed::{ElevatedLayer, MixedLayer};
pub(crate) mod moisture;
mod parcels;
mod precipitation;
pub use precipitation::{Precipitation, PrecipitationSample};
mod roll;

use crate::{Error, State, smooth};
use ascent::Ascent;

/// Atmosphere on the warm side of an advancing boundary, from the ground to the cap.
/// This is a reduced game model for convective weather, not a forecast sounding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sounding {
    /// Air temperature at the ground, degrees Celsius.
    pub temperature: f64,
    /// Dew point at the ground, degrees Celsius, at most the air temperature.
    pub dew_point: f64,
    /// Decrease of ambient temperature per kilometre up to the cap, K/km.
    pub lapse_rate: f64,
    /// Height of the stable cap above the ground datum, metres.
    pub cap: f64,
    /// Upper minus lower horizontal wind in world X/Z, metres per weather second.
    pub shear: [f64; 2],
}

const FREEZING_RANGE: f64 = 38.;

impl Sounding {
    pub(crate) fn valid(self) -> bool {
        (-20.0..=45.0).contains(&self.temperature)
            && (-60.0..=self.temperature).contains(&self.dew_point)
            && (0.0..=10.0).contains(&self.lapse_rate)
            && (1_000.0..=16_000.0).contains(&self.cap)
            && self.shear.iter().all(|v| v.abs() <= 60.0)
    }

    fn base(self) -> f64 {
        (self.temperature - self.dew_point) * ascent::METRES_PER_K
    }

    fn freezing(self) -> [f64; 3] {
        // Normalize the ambient temperature deficit over the range
        // from the melting point to homogeneous freezing at -38 C.
        [
            -self.temperature / FREEZING_RANGE,
            self.lapse_rate / (1000. * FREEZING_RANGE),
            self.cap,
        ]
    }

    fn frozen_cap(self) -> f64 {
        let [base, gradient, cap] = self.freezing();
        smooth(base + gradient * cap)
    }
}

/// A game-supplied cold pool with its leading edge at weather time zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColdPool {
    /// Midpoint of the boundary, world X/Y/Z metres. Y is the ground datum.
    pub origin: [f64; 3],
    /// Direction of advance relative to the moving air, horizontal X/Z.
    pub direction: [f64; 2],
    /// Depth of dense air lifting the warm inflow, metres.
    pub depth: f64,
    /// Temperature deficit relative to the warm side, kelvins.
    pub deficit: f64,
}

const CELLS: usize = 11;
const SPACING: f64 = 4_800.0;

/// One checked source profile. Share it between the headless weather query and the
/// selected cloud recipe. Wind travel and time always come from the supplied state.
#[derive(Clone, Debug)]
pub struct Front {
    seed: u32,
    air: Sounding,
    supply: Option<mixed::Supply>,
    ice: Option<cirrus::Source>,
    deck: Option<deck::Supply>,
    origin: [f64; 3],
    normal: [f64; 2],
    speed: f64,
    shear: [f64; 2],
    cells: Box<[Cell]>,
}

#[derive(Clone, Debug)]
struct Cell {
    along: f64,
    offset: f64,
    nose: f64,
    start: f64,
    trigger_delay: f64,
    supply: f64,
    radius: f64,
    ascent: Ascent,
    core: f64,
    flanks: [Flank; 2],
    phase: f64,
    // Source size and transit time through the head of the cold pool.
    depth: f64,
    roll: Option<roll::Roll>,
    advance: f64,
    turnover: f64,
    organisation: f64,
    descent: [f64; 3],
    trail: Vec<outflow::Fragment>,
    frozen_cap: f64,
}

/// A secondary updraft on the edge of the feeder. Its height, wind
/// integral and time to reach condensation come from its own path.
#[derive(Clone, Debug)]
struct Flank {
    ascent: Ascent,
    core: f64,
    side: f64,
    delay: f64,
}

/// Coarse atmospheric constituents. Rain describes an airborne veil. Its optical
/// extinction is never a surface mass flux.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condensate {
    /// Convective condensate, including mixed-phase towers and shallow outflow.
    Cloud,
    /// Spread outflow at the stable cap.
    Ice,
    /// Falling precipitation above and below cloud base.
    Rain,
}

/// A smooth support in the moving front frame. The axes are distance
/// along the boundary, altitude above datum, and distance along its normal, in m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parcel {
    /// Centre of the support before the horizontal drift of precipitation.
    pub centre: [f64; 3],
    /// Local displacement in metres of hydrometeors falling from cloud
    /// base to the datum. The Y component is negative for a sloping rain
    /// shaft. Drops falling inside the cloud use the incline instead.
    pub descent: [f64; 3],
    /// Local X/Z displacement from the centre to the top of a rising
    /// or falling support, metres. The bottom has the opposite shift.
    /// Zero for the subcloud shaft, detached cloud and spreading ice.
    pub incline: [f64; 2],
    /// Horizontal spread of ice released over a continuous interval.
    pub spread: Option<IceSpread>,
    /// Positive semi-axes, in the same order.
    pub radii: [f64; 3],
    /// Lower cutoff in metres. Only the shaft can carry rain to the datum.
    pub floor: f64,
    /// Relative concentration before the fine-scale erosion, in [0,1].
    pub concentration: f64,
    /// Constituent carried by this parcel.
    pub phase: Condensate,
}

/// The view-independent condensate field at one committed tick. Refill the same
/// storage when sampling repeatedly. No reference is kept to a mutable world.
#[derive(Clone, Debug, PartialEq)]
pub struct FrontFrame {
    // A seek and a continuous run can reach the same field on different
    // simulation ticks. The publication cursor belongs to State.
    weather_time: f64,
    wind: [f64; 2],
    advance: f64,
    freezing: [f64; 3],
    layer: MixedLayer,
    ice: Cirrus,
    deck: Deck,
    origin: [f64; 3],
    normal: [f64; 2],
    parcels: Vec<Parcel>,
}

impl Cell {
    // Equal shares of the gust and incoming warm air, in the frame
    // of the boundary. Free air above it sees the full advance.
    fn inflow(&self) -> f64 {
        0.5 * self.advance
    }

    /// A local pocket can only saturate as far as the inflow travels.
    /// The joined lanes of a line are already moist across their width.
    fn moist_reach(&self, seconds: f64) -> f64 {
        if self.roll.is_some() {
            f64::INFINITY
        } else {
            self.inflow() * seconds.max(0.)
        }
    }
}

impl Front {
    /// Suspended water in kg/m³ represented by a full liquid support.
    /// This normalizes the unresolved cloud margin for light transport.
    pub const CLOUD_WATER: f64 = 0.0002;

    /// Mean terminal speed of the liquid shower in metres per weather second.
    pub const RAIN_FALL_SPEED: f64 = 7.0;
    /// Reference loading of a dense veil of airborne drops in kg/m³.
    pub const RAIN_WATER: f64 = 0.00067 * 2. / 3.;
    /// Whether a cold pool can supply convective cells.
    pub fn has_cold_pool(&self) -> bool {
        !self.cells.is_empty()
    }

    /// Maximum number of simultaneously active supports in this profile.
    pub const MAX_PARCELS: usize = CELLS * parcels::PER_CELL;

    /// Conservative, time-independent local bounds (minimum then maximum,
    /// metres). Reserve a fixed volume in this box even when most cells are
    /// dry. Include lateral outflow at the cap and the last pulse of a cell.
    pub fn bounds(&self) -> [[f64; 3]; 2] {
        if let Some(deck) = &self.deck {
            return deck.bounds(self.air.base());
        }
        if self.cells.is_empty() {
            // The independent layers have their own vertical bounds.
            // Keep the unused deep grid's transform invertible.
            return [[-1.0; 3], [1.0; 3]];
        }
        let mut lo = [f64::INFINITY, -350.0, f64::INFINITY];
        let mut hi = [f64::NEG_INFINITY, 0.0, f64::NEG_INFINITY];
        for cell in &self.cells {
            for fragment in &cell.trail {
                fragment.expand(&mut lo, &mut hi);
            }
            let r = cell.radius;
            let last = cell.supply + parcels::FADE;
            let [mut travel, mut wind] = cell.ascent.drift_at(cell.ascent.height(last));
            // After leaving the main updraft the ice travels in the
            // cap wind. The advancing current runs ahead of it.
            let [u, v] = if cell.ascent.cap_time().is_some_and(|t| t < last) {
                self.outflow_velocity().map(|v| v * parcels::ICE_TRAVEL)
            } else {
                [0.0; 2]
            };
            // A narrow flank can take longer. Include the wind path it
            // can follow before cutoff, without extending the ice path.
            for flank in &cell.flanks {
                let last = cell.supply + parcels::FADE - flank.delay * cell.turnover;
                let [dt, s] = flank.ascent.drift_at(flank.ascent.height(last));
                travel = travel.max(dt);
                wind = wind.max(s);
            }
            let [dx, dz] = self.shear.map(|v| v * wind);
            let rear = cell.inflow() * travel;
            lo[0] = lo[0].min(cell.along - 2.95 * r + dx.min(0.0) + u.min(0.0));
            hi[0] = hi[0].max(cell.along + 2.95 * r + dx.max(0.0) + u.max(0.0));
            lo[2] = lo[2].min(cell.offset - 3.85 * r + dz.min(0.0) - rear + v.min(0.0));
            hi[2] = hi[2].max(cell.offset + 1.6 * r + dz.max(0.0) + v.max(0.0));
            // Low outflow spreads sideways without moving its parent storm.
            lo[2] = lo[2].min(cell.nose - 3.85 * r);
            hi[2] = hi[2].max(cell.nose + 1.6 * r);
            cell.bound_moisture(self.shear, &mut lo, &mut hi);
            cell.bound_margins(self.shear, &mut lo, &mut hi);
            cell.bound_precipitation(self.shear, &mut lo, &mut hi);
            let [fall_x, _, fall_z] = cell.descent;
            lo[0] = lo[0].min(cell.along - 1.13 * r + fall_x);
            hi[0] = hi[0].max(cell.along + 1.13 * r + fall_x);
            lo[2] = lo[2].min(cell.offset - 2.2 * r + fall_z);
            hi[2] = hi[2].max(cell.offset + 0.03 * r + fall_z);
            let base = cell.ascent.base.min(cell.ascent.cap);
            hi[1] = hi[1]
                .max(cell.ascent.cap + 0.4 * r)
                .max(
                    base + 1.19
                        * (cell.ascent.cap - base).min(cell.depth * (1.75 + cell.organisation)),
                )
                .max(2.23 * base + 550.0);
        }
        [lo, hi]
    }

    /// Start with a stratified column and no cold pool. X and Z are
    /// world axes. Add the moist layers present in this air mass.
    ///
    /// # Errors
    /// Refuses unsupported soundings.
    pub fn stratified(seed: u32, air: Sounding) -> Result<Self, Error> {
        if !air.valid() {
            return Err(Error::Invalid);
        }
        Ok(Self {
            seed,
            air,
            supply: None,
            deck: None,
            ice: None,
            origin: [0.0; 3],
            normal: [0.0, 1.0],
            speed: 0.0,
            shear: air.shear,
            cells: Box::default(),
        })
    }

    /// Prepare a cold pool and the ascent of each column along its leading edge.
    ///
    /// # Errors
    /// Refuses non-finite, inverted or unsupported soundings and ill-defined fronts.
    pub fn new(seed: u32, air: Sounding, pool: ColdPool) -> Result<Self, Error> {
        Self::prepare(seed, air, pool, false)
    }

    /// Lift one feeder and its flanks in a local pocket of moist air.
    /// Use the same centre sounding, lift, and random draws as the middle
    /// of a full line. The narrow pocket cannot maintain the saturated
    /// shelf that spans neighbouring cells. Its shower still sheds scud.
    ///
    /// # Errors
    /// Accepts the same soundings and cold pools as [Self::new].
    pub fn isolated(seed: u32, air: Sounding, pool: ColdPool) -> Result<Self, Error> {
        Self::prepare(seed, air, pool, true)
    }

    fn prepare(seed: u32, air: Sounding, pool: ColdPool, isolated: bool) -> Result<Self, Error> {
        let [nx, nz] = pool.direction;
        let length = nx.hypot(nz);
        if !air.valid()
            || !pool.origin.iter().all(|v| v.abs() <= 1.0e8)
            || !length.is_finite()
            || length < 1e-6
            || !(0.0..=20.0).contains(&pool.deficit)
            || !(1.0..=3_000.0).contains(&pool.depth)
        {
            return Err(Error::Invalid);
        }
        let normal = [nx / length, nz / length];
        let [x, z] = normal;
        let [u, v] = air.shear;
        let shear = [z * u - x * v, x * u + z * v];
        // Reduced gravity for a shallow cold current of approximately uniform depth.
        let speed = (9.81 * pool.depth * pool.deficit / (273.15 + air.temperature)).sqrt();
        let column = |i| {
            let hash = |stream| random(seed, i, stream);
            let along = (i as f64 - (CELLS / 2) as f64 + 0.44 * (hash(1) - 0.5)) * SPACING;
            // Corrugation of the front varies lift and arrival, not just appearance.
            let offset = (hash(2) - 0.5) * 0.8 * SPACING;
            let lift = speed * (0.82 + 0.46 * hash(3));
            let radius = SPACING * (0.47 + 0.24 * hash(6));
            let organisation = hash(8);
            // The core of unsaturated inflow is narrower than its cloud.
            let core = radius * (0.15 + 0.55 * organisation);
            let ascent = Ascent::solve(air, lift, core);
            // Falling drops share the mean wind already integrated into
            // the front origin. In its moving frame only differential
            // advection and the propagation of the boundary remain.
            let fraction = 0.5 * ascent.base / air.cap;
            let travel = ascent.base / Self::RAIN_FALL_SPEED;
            let descent = if ascent.time_at(ascent.base + parcels::RAIN_DEPTH).is_some() {
                [
                    shear[0] * fraction * travel,
                    -ascent.base,
                    (shear[1] * fraction - speed) * travel,
                ]
            } else {
                [0.0; 3]
            };
            // A narrower pulse shares the feeder but draws more dry
            // air through its margin. Allow either side to rise first.
            let first = if hash(9) < 0.5 { -1.0 } else { 1.0 };
            let flanks = std::array::from_fn(|j| {
                let k = if j == 0 { 10 } else { 14 };
                let edge = core * (0.36 + 0.50 * hash(k));
                let flank_lift = lift * (0.72 + 0.27 * hash(k + 1));
                let side = (if j == 0 { first } else { -first }) * (0.57 + 0.53 * hash(k + 2));
                Flank {
                    ascent: Ascent::solve(air, flank_lift, edge),
                    core: edge,
                    side,
                    delay: (if j == 0 { 0.46 } else { 1.34 }) + 0.83 * hash(k + 3),
                }
            });
            let mut cell = Cell {
                along,
                offset,
                nose: offset,
                start: -360.0 + 620.0 * hash(4) + along.abs() / 44.0,
                trigger_delay: hash(4),
                supply: 1050.0 + 680.0 * hash(5),
                radius,
                depth: pool.depth,
                roll: (!isolated).then(|| roll::Roll::new(pool.deficit, pool.depth, radius, lift)),
                advance: speed,
                turnover: radius / lift.max(1.0),
                organisation,
                ascent,
                core,
                flanks,
                descent,
                phase: hash(7) * std::f64::consts::TAU,
                trail: Vec::new(),
                frozen_cap: air.frozen_cap(),
            };
            cell.trail = outflow::Fragment::from_cell(&cell, shear, speed);
            cell
        };
        let cells = if isolated {
            Box::<[Cell]>::from([column(CELLS / 2)])
        } else {
            let mut cells = std::array::from_fn(column);
            roll::couple(&mut cells, speed);
            Box::from(cells)
        };
        Ok(Self {
            seed,
            air,
            supply: None,
            deck: None,
            ice: None,
            origin: pool.origin,
            normal,
            speed,
            shear,
            cells,
        })
    }

    /// Initiate this line at the middle of the cold pool, at the given
    /// weather time in seconds. A lifting disturbance propagates in both
    /// directions along the boundary at the reduced-gravity speed. A cell
    /// begins to rise within one local turnover after its arrival.
    ///
    /// Ambient shallow cloud and high ice keep their independent ages.
    /// Calling this again replaces the trigger even after a shift in epoch.
    ///
    /// # Errors
    /// Rejects a non-finite trigger time.
    pub fn with_local_trigger(mut self, time: f64) -> Result<Self, Error> {
        if !time.is_finite() {
            return Err(Error::Invalid);
        }
        if self.speed > 0.0 {
            for cell in &mut self.cells {
                let arrival = cell.along.abs() / self.speed;
                cell.start = time + arrival + cell.trigger_delay * cell.turnover;
            }
        }
        Ok(self)
    }

    /// Transport of small eddies within the moving boundary, in local axes.
    /// Horizontal motion follows the upper wind as it separates from surface
    /// flow. The vertical component is the characteristic inflow speed.
    pub fn detail_velocity(&self) -> [f64; 3] {
        [self.shear[0], self.speed, self.shear[1]]
    }

    /// Velocity of spreading ice in local horizontal axes, metres per weather second.
    pub fn outflow_velocity(&self) -> [f64; 2] {
        [self.shear[0], self.shear[1] - self.speed]
    }

    /// Relative motion across a fresh ice layer, in local X/Z metres.
    /// Use the mean initial thickness of the feeders and half the maximum
    /// residence time. Uniform translation contributes no strain.
    pub fn outflow_shear(&self) -> [f64; 2] {
        if self.cells.is_empty() {
            return [0.0; 2];
        }
        let mean = self.cells.iter().map(|c| c.radius).sum::<f64>() / self.cells.len() as f64;
        let fraction = parcels::ICE_DEPTH * mean / self.air.cap;
        self.shear
            .map(|v| v * fraction * (0.5 * parcels::ICE_TRAVEL))
    }

    /// The geometry and concentrations implied by the committed weather.
    pub fn frame(&self, state: &State) -> FrontFrame {
        let mut frame = FrontFrame {
            weather_time: state.time(),
            wind: state.parameters().wind,
            advance: self.speed,
            freezing: [0.; 3],
            layer: MixedLayer::default(),
            ice: Cirrus::default(),
            deck: Deck::default(),
            origin: self.origin,
            normal: self.normal,
            parcels: Vec::with_capacity(CELLS * parcels::PER_CELL),
        };
        self.sample_into(state, &mut frame);
        frame
    }

    /// Re-evaluate the field without allocating a new parcel list.
    pub fn sample_into(&self, state: &State, frame: &mut FrontFrame) {
        let time = state.time();
        let [dx, dz] = state.travel();
        let [x, y, z] = self.origin;
        let [nx, nz] = self.normal;
        frame.origin = [
            x + dx + nx * self.speed * time,
            y,
            z + dz + nz * self.speed * time,
        ];
        frame.normal = self.normal;
        frame.weather_time = time;
        frame.wind = state.parameters().wind;
        frame.advance = self.speed;
        frame.freezing = if self.has_cold_pool() {
            self.air.freezing()
        } else {
            [0.; 3]
        };
        self.sample_layer(state, &mut frame.layer);
        self.sample_ice(state, &mut frame.ice);
        self.sample_deck(state, &mut frame.deck);
        if self.deck.is_some() {
            frame.origin = self.origin;
        }
        frame.parcels.clear();
        let controls = state.parameters();
        let cap = self.outflow_velocity();
        for cell in &self.cells {
            cell.emit(time, self.shear, cap, controls, &mut frame.parcels);
        }
        debug_assert!(frame.parcels.len() <= CELLS * parcels::PER_CELL);
    }
}

impl FrontFrame {
    /// World centre in metres, including integrated advection.
    pub fn origin(&self) -> [f64; 3] {
        self.origin
    }

    /// Horizontal world unit normal of this boundary.
    pub fn normal(&self) -> [f64; 2] {
        self.normal
    }

    /// Shallow cloud in the surrounding air, when present.
    pub fn mixed_layer(&self) -> Option<&MixedLayer> {
        (!self.layer.parcels().is_empty()).then_some(&self.layer)
    }

    /// World origin carried by the air at the cap, metres. Both the
    /// storm anvil and any surrounding cirrus move with this air.
    pub fn outflow_origin(&self) -> [f64; 3] {
        self.ice.origin()
    }

    /// Sheared upper ice, when present.
    pub fn cirrus(&self) -> Option<&Cirrus> {
        (!self.ice.releases().is_empty()).then_some(&self.ice)
    }

    /// A lifted sheet sampled at this time, including currently dry columns.
    pub fn deck(&self) -> Option<&Deck> {
        (!self.deck.columns().is_empty()).then_some(&self.deck)
    }

    /// Ambient freezing profile of convective cloud in the line frame.
    /// The first two values give the temperature deficit in units of
    /// 38 K at the datum and its change per metre. The third is the
    /// cap height above datum. Apply smoothstep from 0 to 1 to the
    /// deficit to estimate the frozen share. A separate deck or ice
    /// sheet retains its own phase.
    pub fn freezing_profile(&self) -> [f64; 3] {
        self.freezing
    }

    /// Frozen fraction of the convective source at a world height in metres.
    /// Spreading ice and the separate high veil keep their own phase.
    ///
    /// # Errors
    /// Refuses a non-finite height.
    pub fn frozen_fraction(&self, height: f64) -> Result<f64, Error> {
        if !height.is_finite() {
            return Err(Error::Invalid);
        }
        let [base, gradient, cap] = self.freezing;
        let y = (height - self.origin[1]).clamp(0., cap);
        Ok(smooth(base + gradient * y))
    }

    fn phases(&self, [water, anvil, rain]: [f64; 3], y: f64) -> Result<[f64; 3], Error> {
        let frozen = self.frozen_fraction(y)? * water;
        Ok([water - frozen, anvil.max(frozen), rain])
    }

    /// Active supports in the deep front only. A clear or expired line has none.
    pub fn parcels(&self) -> &[Parcel] {
        &self.parcels
    }

    /// Horizontal maxima of convective liquid, ice and falling rain
    /// at a world height in metres. Only the deep front's parcels contribute.
    /// The three maxima can be kilometres apart.
    ///
    /// # Errors
    /// Refuses a non-finite height.
    pub fn parcel_maxima(&self, height: f64) -> Result<[f64; 3], Error> {
        if !height.is_finite() {
            return Err(Error::Invalid);
        }
        let y = height - self.origin[1];
        let mut peaks = [0.0_f64; 3];
        for p in &self.parcels {
            // Drift and tilt only translate a horizontal slice. Its peak
            // lies on the axis. In spreading ice choose the youngest
            // endpoint, where both horizontal distance and dilution vanish.
            let [x, _, z] = p.centre;
            let [dx, dz] = p.spread.map_or([0.; 2], |ice| ice.travel);
            let peak = p.profile([x - 0.5 * dx, y, z - 0.5 * dz]);
            let i = p.phase as usize;
            peaks[i] = peaks[i].max(peak);
        }
        // Phase varies only with height, so taking the horizontal
        // maximum commutes with the split and union of the two sources.
        self.phases(peaks, height)
    }

    /// Coarse liquid, ice and airborne rain concentrations at a world-space point,
    /// each in [0,1]. Overlapping lobes of the same constituent form a union.
    ///
    /// # Errors
    /// Refuses non-finite coordinates.
    pub fn concentrations(&self, world: [f64; 3]) -> Result<[f64; 3], Error> {
        let (mut value, crystals) = self.constituents(world)?;
        value[1] = value[1].max(crystals);
        self.phases(value, world[1])
    }

    /// Cloud, outflow ice and precipitation, plus the separate fraction of
    /// crystals from the upper supply. The first entry is convective
    /// water before the phase split, or stratified cloud. This lets
    /// optics apply the occupancy threshold once across the transition.
    ///
    /// # Errors
    /// Refuses non-finite coordinates.
    pub fn constituents(&self, world: [f64; 3]) -> Result<([f64; 3], f64), Error> {
        if !world.iter().all(|v| v.is_finite()) {
            return Err(Error::Invalid);
        }
        let [nx, nz] = self.normal;
        let [x, y, z] = std::array::from_fn(|i| world[i] - self.origin[i]);
        let local = [nz * x - nx * z, y, nx * x + nz * z];
        let mut out = self
            .deck()
            .map_or([0.; 3], |sheet| sheet.concentrations(world));
        if let Some(layer) = self.mixed_layer() {
            let origin = layer.origin();
            let [u, h, v] = std::array::from_fn(|i| world[i] - origin[i]);
            out[0] = out[0].max(layer.concentration([nz * u - nx * v, h, nx * u + nz * v]));
        }
        let crystals = self.cirrus().map_or(0.0, |ice| {
            let origin = ice.origin();
            let [u, h, v] = std::array::from_fn(|i| world[i] - origin[i]);
            ice.concentration([nz * u - nx * v, h, nx * u + nz * v])
        });
        for parcel in &self.parcels {
            let density = parcel.at(local);
            let value = &mut out[parcel.phase as usize];
            *value = value.max(density);
        }
        Ok((out, crystals))
    }
}

impl Parcel {
    fn at(&self, mut local: [f64; 3]) -> f64 {
        let [dx, dy, dz] = self.descent;
        if self.incline.iter().any(|v| v.abs() > 0.0) {
            let offset = (local[1] - self.centre[1]) / self.radii[1];
            local[0] -= self.incline[0] * offset;
            local[2] -= self.incline[1] * offset;
        }
        if dy < 0.0 {
            let descended = (1.0 + local[1] / dy).clamp(0.0, 1.0);
            local[0] -= dx * descended;
            local[2] -= dz * descended;
        }
        self.profile(local)
    }

    fn profile(&self, local: [f64; 3]) -> f64 {
        if local[1] <= self.floor || self.concentration == 0.0 {
            return 0.0;
        }
        let floor = smooth((local[1] - self.floor) / (0.4 * self.radii[1]).min(350.0));
        if let Some(spread) = self.spread {
            return self.concentration * floor * spread.profile(self, local);
        }
        let norm2 = (0..3)
            .map(|i| ((local[i] - self.centre[i]) / self.radii[i]).powi(2))
            .sum::<f64>();
        self.concentration * floor * (1.0 - norm2).max(0.0)
    }
}

fn random(seed: u32, index: usize, stream: u32) -> f64 {
    let site = u32::try_from(index).expect("fixed number of cells");
    crate::field::lattice_random(seed, site, 0, 0, stream)
}
