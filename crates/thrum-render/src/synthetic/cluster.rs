//! Compact, deterministic 3D light lists for a checked synthetic view.
//! The source registry is external; these are prepared per-view GPU products.

use super::RenderError;
use super::view::{Projection, SyntheticView};
use crate::records::{Bounds, ClusterHead, LocalSource};
use bytemuck::{Zeroable, bytes_of};
use glam::Vec3;
use std::cmp::Ordering;

pub(super) use crate::shader_constants::{CLUSTER_X as X, CLUSTER_Y as Y, CLUSTER_Z as Z};
const COUNT: usize = X * Y * Z;
/// The most lights one cell holds: as many as a scene made with the SDK may show, so that lamps
/// which overlap are never cut from a cell, whose straight edges would show.
pub(super) const CAPACITY: usize = 256;
pub(super) const GPU_MAX_SOURCES: usize = 4;

/// One finite-radius local source. Position is in world coordinates and intensity is linear
/// RGB candela.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SyntheticPointLight {
    /// World-space position.
    pub position: [f32; 3],
    /// Positive finite influence radius in world units.
    pub radius: f32,
    /// Finite nonnegative RGB intensity.
    pub candela: [f32; 3],
    /// The cone the light leaves in. `None` shines all round.
    pub cone: Option<LightCone>,
    /// The box the glowing body fills, as the way from the position to the middle of three of its
    /// faces, in world units and square to one another. Nothing inside the box shades the light,
    /// so a lamp shines out of the model it is drawn with. All zero is a point.
    pub body: [[f32; 3]; 3],
    /// Set for a lamp in somebody's hand, which is close to the eye or to a body all the time.
    pub carried: Option<CarriedLight>,
}

/// The part of the picture reached by lamps that came, went or shine half as brightly or twice as since the last
/// picture, whose lamps `last` holds and then these: its left, top, right and bottom, as shares of the picture,
/// or nothing but zeros. A lamp that is carried or dims does neither from one picture to the next. Among
/// hundreds nobody looks for the one.
pub(super) fn jumped(
    last: &mut Vec<SyntheticPointLight>,
    lamps: &[SyntheticPointLight],
    view: &SyntheticView,
) -> [f32; 4] {
    const LOOKED_THROUGH: usize = 256;
    let light = |lamp: &SyntheticPointLight| lamp.candela.iter().sum::<f32>();
    let goes_on = |a: &SyntheticPointLight, b: &SyntheticPointLight| {
        let (before, now) = (light(a), light(b));
        Vec3::from(a.position).distance_squared(Vec3::from(b.position)) < 1.0
            && (now - before).abs() <= 0.5 * now.max(before)
    };
    let mut cells: Option<[usize; 4]> = None;
    if lamps.len().max(last.len()) <= LOOKED_THROUGH {
        for (these, others) in [(lamps, &**last), (&**last, lamps)] {
            for (at, lamp) in these.iter().enumerate() {
                // They mostly come in the order they came in, and are sorted anew as the camera moves.
                let stays = others.get(at).is_some_and(|other| goes_on(other, lamp))
                    || others.iter().any(|other| goes_on(other, lamp));
                if !stays
                    && lamp.is_lit()
                    && let Some((low, high)) = bounds(*lamp, view)
                {
                    let [left, low_row, right, high_row] =
                        cells.unwrap_or([low[0], low[1], high[0], high[1]]);
                    cells = Some([
                        left.min(low[0]),
                        low_row.min(low[1]),
                        right.max(high[0]),
                        high_row.max(high[1]),
                    ]);
                }
            }
        }
    }
    last.clear();
    last.extend(lamps);
    cells.map_or([0.0; 4], |[left, low, right, high]| {
        let share = |cells: usize, of: usize| cells as f32 / of as f32;
        // Rows of cells count upwards.
        [
            share(left, X),
            share(Y - 1 - high, Y),
            share(right + 1, X),
            share(Y - low, Y),
        ]
    })
}

/// What sets a lamp in somebody's hand apart from one that hangs in a room.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CarriedLight {
    /// The light of a point grows without end as a surface comes up to it, and a lantern held up to
    /// a wall burns a white hole in it. This one comes to no more than it gives at this distance,
    /// in world units.
    pub soft: f32,
    /// Where the lamp is drawn in the hand of the player whose eye this is. What is drawn that close
    /// ([`SyntheticView::with_hand`]) takes its light from there, and no shadow.
    pub hand: Option<[f32; 3]>,
    /// Where whoever carries it stands. They do not shade it, nor what they wear and hold.
    pub carrier: Option<Carrier>,
}

impl CarriedLight {
    pub(super) fn valid(self) -> bool {
        (0.0..=MAX_LIGHT_RADIUS).contains(&self.soft)
            && self.hand.is_none_or(|at| Vec3::from_array(at).is_finite())
            && self.carrier.is_none_or(|carrier| carrier.valid())
    }
}

/// The upright cylinder that somebody who carries a lamp stands in. It tells one carrier from another: what is
/// left out of a lamp's shadows is what the picture says is carried ([`PictureRows::of_carrier`],
/// [`RAY_OF_CARRIER`]) and stands here. A wall that has its origin here shades like any other.
///
/// [`PictureRows::of_carrier`]: super::PictureRows::of_carrier
/// [`RAY_OF_CARRIER`]: crate::contribution::RAY_OF_CARRIER
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Carrier {
    /// The middle of its lower end, in world space.
    pub foot: [f32; 3],
    /// Its radius, in world units.
    pub radius: f32,
    /// Its height, in world units.
    pub height: f32,
}

impl Carrier {
    /// Whether somebody who carries a lamp, or what they wear or hold, is the carrier of this one when it
    /// stands at a place.
    pub(crate) fn holds(&self, lamp: [f32; 3], at: [f32; 3]) -> bool {
        let [x, y, z] = std::array::from_fn(|axis| at[axis] - self.foot[axis]);
        x.hypot(z) <= self.radius && (-SOLE..=self.height).contains(&y)
            || Vec3::from_array(lamp).distance(Vec3::from_array(at)) <= HELD_BY
    }

    fn valid(&self) -> bool {
        Vec3::from_array(self.foot).is_finite()
            && [self.radius, self.height]
                .iter()
                .all(|size| size.is_finite() && *size >= 0.0)
    }
}

/// How far below the foot of a carrier what they wear may start, in world units.
const SOLE: f32 = 0.05;
/// How far from the flame the middle of what it is held by may be, in world units: the stick of a torch, or the
/// frame of a lantern.
const HELD_BY: f32 = 0.3;
/// What is in the hand is drawn at no more than a quarter of its distance, so its light is as soft
/// as if it stood this far from the lamp, in world units.
const IN_HAND: f32 = 1.2;

/// The spread of a light that shines one way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightCone {
    /// Unit world direction the light travels along the middle of its cone.
    pub direction: [f32; 3],
    /// Angle from the middle to where the light starts to fall, in radians.
    pub inner: f32,
    /// Angle from the middle to where no light is left, in radians, above `inner` and at most π.
    pub outer: f32,
}

impl LightCone {
    /// The lane the shader multiplies by the direction from the light: an axis scaled so that the
    /// product runs from zero at the outer angle to one at the inner.
    fn lane(self) -> [f32; 4] {
        let (outer, inner) = (self.outer.cos(), self.inner.cos());
        let scale = 1.0 / (inner - outer);
        (Vec3::from_array(self.direction) * scale)
            .extend(-outer * scale)
            .to_array()
    }

    fn valid(self) -> bool {
        (Vec3::from_array(self.direction).length_squared() - 1.0).abs() < 1e-3
            && self.inner >= 0.0
            && self.outer <= std::f32::consts::PI
            && self.inner.cos() - self.outer.cos() > 1e-4
    }
}

/// The largest intensity a light may have in one channel, in candela: a stadium floodlight's.
pub const MAX_CANDELA: f32 = 100_000.0;
/// The largest reach a light may have, in world units.
pub const MAX_LIGHT_RADIUS: f32 = 128.0;
/// The least a light's body may measure from its middle to a face, in world units.
const MIN_BODY: f32 = 1e-4;

impl SyntheticPointLight {
    /// A light that is off, all round and with no body: what an unused place holds, and what a
    /// light names only its own values over.
    pub const DARK: Self = Self {
        position: [0.0; 3],
        radius: 1.0,
        candela: [0.0; 3],
        cone: None,
        body: [[0.0; 3]; 3],
        carried: None,
    };

    /// Whether it gives any light.
    pub(super) fn is_lit(&self) -> bool {
        self.radius > 0.0 && self.candela.iter().any(|channel| *channel > 0.0)
    }

    /// The body's axes, each scaled so that its product with an offset from the position is one at
    /// the face it points at. A point has none.
    pub(super) fn body_lanes(&self) -> [[f32; 4]; 3] {
        self.body.map(|axis| {
            let axis = Vec3::from_array(axis);
            (axis / axis.length_squared().max(f32::MIN_POSITIVE))
                .extend(0.0)
                .to_array()
        })
    }

    /// Whether the body is a point or a box with a size on every axis.
    fn has_valid_body(&self) -> bool {
        let sizes = self.body.map(|axis| Vec3::from_array(axis).length());
        sizes.iter().all(|size| *size == 0.0)
            || sizes
                .iter()
                .all(|size| (MIN_BODY..=MAX_LIGHT_RADIUS).contains(size))
    }

    /// How much its light matters to a picture taken from `eye`: brighter and nearer matters more.
    pub(super) fn matters_from(&self, eye: Vec3) -> f32 {
        let away = (Vec3::from_array(self.position) - eye).length_squared();
        Vec3::from_array(self.candela).max_element() / (1.0 + away)
    }

    /// The smallest sphere round everything the light reaches. A narrow cone's is much smaller
    /// than its whole radius, which keeps it out of the cells behind and beside it.
    fn reach(self) -> ([f32; 3], f32) {
        match self.cone {
            Some(cone) if cone.outer < std::f32::consts::FRAC_PI_4 => {
                let half = self.radius / (2.0 * cone.outer.cos());
                let centre =
                    Vec3::from_array(self.position) + Vec3::from_array(cone.direction) * half;
                (centre.to_array(), half)
            }
            _ => (self.position, self.radius),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Candidate {
    index: u32,
    score: f32,
}

enum ScoreGeometry {
    Orthographic,
    Perspective {
        view: glam::Mat4,
        fx: f32,
        fy: f32,
        depths: [f32; Z],
    },
}

impl ScoreGeometry {
    fn new(view: &SyntheticView) -> Self {
        match view.projection() {
            Projection::OrthographicFixture => Self::Orthographic,
            Projection::Perspective {
                view,
                fx,
                fy,
                near,
                far,
            } => Self::Perspective {
                view,
                fx,
                fy,
                depths: std::array::from_fn(|z| {
                    near * (far / near).powf((z as f32 + 0.5) / Z as f32)
                }),
            },
        }
    }

    fn light_position(&self, world: [f32; 3]) -> [f32; 3] {
        match self {
            Self::Orthographic => world,
            Self::Perspective { view, .. } => {
                view.transform_point3(Vec3::from_array(world)).to_array()
            }
        }
    }

    fn center(&self, x: usize, y: usize, z: usize) -> [f32; 3] {
        let nx = -1.0 + 2.0 * (x as f32 + 0.5) / X as f32;
        let ny = -1.0 + 2.0 * (y as f32 + 0.5) / Y as f32;
        match self {
            Self::Orthographic => [nx, ny, (z as f32 + 0.5) / Z as f32],
            Self::Perspective { fx, fy, depths, .. } => {
                let depth = depths[z];
                [nx * depth / fx, ny * depth / fy, -depth]
            }
        }
    }
}

/// GPU bytes and diagnosed quality degradation. Empty arrays carry one dummy
/// record so all four bind-group entries remain valid on baseline WebGPU.
pub(super) struct ClusterTable {
    pub(super) lights: Vec<u8>,
    pub(super) heads: Vec<u8>,
    pub(super) indices: Vec<u8>,
    pub(super) bounds: Vec<u8>,
    pub(super) dropped_references: usize,
    pub(super) dropped_sources: usize,
    pub(super) active: bool,
    /// How many lights each cell holds, and the room for [`Self::cell`] of them in every cell.
    lens: Vec<u16>,
    candidates: Vec<Candidate>,
    max_lights: usize,
}

impl ClusterTable {
    fn empty() -> Self {
        Self {
            lights: bytes_of(&LocalSource::zeroed()).to_vec(),
            heads: bytes_of(&ClusterHead::zeroed()).to_vec(),
            indices: bytes_of(&0_u32).to_vec(),
            bounds: Vec::new(),
            dropped_references: 0,
            dropped_sources: 0,
            active: false,
            lens: Vec::new(),
            candidates: Vec::new(),
            max_lights: 0,
        }
    }

    pub(super) fn build(
        lights: &[SyntheticPointLight],
        view: &SyntheticView,
    ) -> Result<Self, RenderError> {
        if lights.len() > 4096 {
            return Err(RenderError::LocalLightCount);
        }
        let mut table = Self::empty();
        table.max_lights = lights.len();
        if table.max_lights != 0 {
            table.lens.resize(COUNT, 0);
            table
                .candidates
                .resize(COUNT * table.cell(), Candidate::default());
            let [lights, heads, indices] = table.byte_capacities();
            table.lights.reserve(lights);
            table.heads.reserve(heads);
            table.indices.reserve(indices);
        }
        table.rebuild(lights, view)?;
        Ok(table)
    }

    pub(super) fn build_gpu(
        lights: &[SyntheticPointLight],
        view: &SyntheticView,
    ) -> Result<Self, RenderError> {
        if lights.is_empty() || lights.len() > GPU_MAX_SOURCES {
            return Err(RenderError::GpuLocalLightCount);
        }
        let mut table = Self::empty();
        table.max_lights = lights.len();
        table
            .lights
            .reserve(table.max_lights * size_of::<LocalSource>());
        table.bounds.reserve(table.max_lights * size_of::<Bounds>());
        table.repack_gpu(lights, view)?;
        Ok(table)
    }

    /// Pack only moving source records and conservative projected cell bounds;
    /// GPU work writes the full head/index grid before the forward pass.
    pub(super) fn repack_gpu(
        &mut self,
        lights: &[SyntheticPointLight],
        view: &SyntheticView,
    ) -> Result<(), RenderError> {
        let retained = &lights[..lights.len().min(self.max_lights)];
        for light in retained.iter().copied() {
            validate(light)?;
        }
        self.lights.clear();
        self.bounds.clear();
        for light in retained.iter().copied() {
            pack_light(light, &mut self.lights);
            let cell_bounds = if light.candela.iter().any(|value| *value > 0.0) {
                bounds(light, view)
            } else {
                None
            };
            pack_bounds(cell_bounds, &mut self.bounds);
        }
        for _ in retained.len()..self.max_lights {
            self.lights
                .extend_from_slice(bytes_of(&LocalSource::zeroed()));
            pack_bounds(None, &mut self.bounds);
        }
        self.active = retained
            .iter()
            .any(|light| light.candela.iter().any(|value| *value > 0.0));
        self.dropped_sources = lights.len().saturating_sub(self.max_lights);
        self.dropped_references = 0;
        Ok(())
    }

    /// The most lights one cell of this table holds.
    fn cell(&self) -> usize {
        self.max_lights.min(CAPACITY)
    }

    pub(super) fn capacities(&self) -> [u64; 3] {
        self.byte_capacities().map(|bytes| bytes as u64)
    }

    fn byte_capacities(&self) -> [usize; 3] {
        let heads = if self.max_lights == 0 { 1 } else { COUNT };
        [
            self.max_lights.max(1) * size_of::<LocalSource>(),
            heads * size_of::<ClusterHead>(),
            (COUNT * self.cell()).max(1) * size_of::<u32>(),
        ]
    }

    /// Reuse the bounded candidate and packed-byte capacity across live views.
    pub(super) fn rebuild(
        &mut self,
        lights: &[SyntheticPointLight],
        view: &SyntheticView,
    ) -> Result<(), RenderError> {
        let retained = &lights[..lights.len().min(self.max_lights)];
        for light in retained.iter().copied() {
            validate(light)?;
        }
        self.dropped_sources = lights.len().saturating_sub(self.max_lights);
        let lights = retained;
        if !lights.iter().any(|light| {
            light.candela.iter().any(|value| *value > 0.0) && bounds(*light, view).is_some()
        }) {
            // The shader's uniform off-state returns before reading clusters.
            // Keep valid minimal bindings without preparing a dead 3D grid.
            self.lights.clear();
            self.lights
                .extend_from_slice(bytes_of(&LocalSource::zeroed()));
            self.heads.clear();
            self.heads
                .extend_from_slice(bytes_of(&ClusterHead::zeroed()));
            self.indices.clear();
            self.indices.extend_from_slice(bytes_of(&0_u32));
            self.dropped_references = 0;
            self.active = false;
            return Ok(());
        }
        let cell = self.cell();
        // Only a cell that may overflow needs to know which of its lights matter least.
        let ranked = self.max_lights > cell;
        self.lens.clear();
        self.lens.resize(COUNT, 0);
        self.candidates.resize(COUNT * cell, Candidate::default());
        let score_geometry = ScoreGeometry::new(view);
        self.lights.clear();
        self.heads.clear();
        self.indices.clear();
        let mut dropped = 0;
        for (index, light) in lights.iter().copied().enumerate() {
            pack_light(light, &mut self.lights);
            if light.candela.iter().all(|value| *value == 0.0) {
                continue;
            }
            let Some((lo, hi)) = bounds(light, view) else {
                continue;
            };
            let index = u32::try_from(index).map_err(|_| RenderError::LocalLightCount)?;
            let score_position = score_geometry.light_position(light.position);
            let intensity = light.candela.into_iter().fold(0.0, f32::max);
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    for x in lo[0]..=hi[0] {
                        if matches!(view.projection(), Projection::OrthographicFixture)
                            && !intersects(light, x, y, z)
                        {
                            continue;
                        }
                        let at = (z * Y + y) * X + x;
                        let slot = &mut self.candidates[at * cell..(at + 1) * cell];
                        let candidate = Candidate {
                            index,
                            score: if ranked {
                                score(score_position, intensity, x, y, z, &score_geometry)
                            } else {
                                0.0
                            },
                        };
                        let len = usize::from(self.lens[at]);
                        if len < cell {
                            slot[len] = candidate;
                            self.lens[at] += 1;
                        } else {
                            dropped += 1;
                            let worst = slot.iter().enumerate().min_by(|a, b| {
                                a.1.score
                                    .total_cmp(&b.1.score)
                                    .then_with(|| b.1.index.cmp(&a.1.index))
                            });
                            if let Some((worst_index, weakest)) = worst
                                && (candidate.score.total_cmp(&weakest.score) == Ordering::Greater
                                    || (candidate.score.total_cmp(&weakest.score)
                                        == Ordering::Equal
                                        && candidate.index < weakest.index))
                            {
                                slot[worst_index] = candidate;
                            }
                        }
                    }
                }
            }
        }
        if self.lights.is_empty() {
            self.lights
                .extend_from_slice(bytes_of(&LocalSource::zeroed()));
        }
        for (len, slot) in self.lens.iter().zip(self.candidates.chunks_exact_mut(cell)) {
            let slot = &mut slot[..usize::from(*len)];
            if ranked {
                slot.sort_unstable_by_key(|candidate| candidate.index);
            }
            let offset = u32::try_from(self.indices.len() / size_of::<u32>())
                .map_err(|_| RenderError::ClusterIndexCapacity)?;
            self.heads.extend_from_slice(bytes_of(&ClusterHead {
                offset,
                count: u32::from(*len),
            }));
            for candidate in slot {
                self.indices.extend_from_slice(bytes_of(&candidate.index));
            }
        }
        if self.indices.is_empty() {
            self.indices.extend_from_slice(bytes_of(&0_u32));
            self.active = false;
        } else {
            self.active = true;
        }
        self.dropped_references = dropped;
        Ok(())
    }
}

fn validate(light: SyntheticPointLight) -> Result<(), RenderError> {
    if !light.position.iter().all(|v| v.is_finite())
        || !(0.0..=MAX_LIGHT_RADIUS).contains(&light.radius)
        || light.radius == 0.0
        || !light.has_valid_body()
        || !light.carried.is_none_or(CarriedLight::valid)
        || !light.cone.is_none_or(LightCone::valid)
        || !light
            .candela
            .iter()
            .all(|v| v.is_finite() && (0.0..=MAX_CANDELA).contains(v))
    {
        return Err(RenderError::InvalidLighting);
    }
    Ok(())
}

/// Six lanes for each of the sixteen lamps that light a ray's hit.
pub(super) const HIT_LAMP_LANES: usize = 96;

/// The lamps that a ray's hit is lit by: the ones that matter most from `eye`, packed for the
/// ray config, and how many there are.
pub(super) fn hit_lamps(
    lights: &[SyntheticPointLight],
    eye: Vec3,
) -> ([[f32; 4]; HIT_LAMP_LANES], u32) {
    let mut lit: Vec<_> = lights.iter().filter(|light| light.is_lit()).collect();
    let mut packed = [[0.0; 4]; HIT_LAMP_LANES];
    let most = packed.len() / 6;
    if lit.len() > most {
        lit.select_nth_unstable_by(most, |a, b| {
            b.matters_from(eye).total_cmp(&a.matters_from(eye))
        });
        lit.truncate(most);
    }
    for (lanes, light) in packed.as_chunks_mut::<6>().0.iter_mut().zip(&lit) {
        let LocalSource {
            position_radius,
            candela,
            cone,
            hand: _,
        } = local_source(**light);
        let [x, y, z] = light.body_lanes();
        *lanes = [position_radius, candela, cone, x, y, z];
    }
    (packed, u32::try_from(lit.len()).unwrap_or(u32::MAX))
}

fn pack_light(light: SyntheticPointLight, out: &mut Vec<u8>) {
    out.extend_from_slice(bytes_of(&local_source(light)));
}

fn local_source(light: SyntheticPointLight) -> LocalSource {
    let carried = light.carried.unwrap_or_default();
    LocalSource {
        position_radius: Vec3::from_array(light.position)
            .extend(light.radius)
            .to_array(),
        candela: Vec3::from_array(light.candela)
            .extend(carried.soft.powi(2))
            .to_array(),
        cone: light.cone.map_or([0.0, 0.0, 0.0, 1.0], LightCone::lane),
        hand: carried.hand.map_or([0.0; 4], |at| {
            Vec3::from_array(at).extend(IN_HAND * IN_HAND).to_array()
        }),
    }
}

fn pack_bounds(bounds: Option<([usize; 3], [usize; 3])>, out: &mut Vec<u8>) {
    let (lo, hi) = bounds.unwrap_or(([usize::MAX; 3], [0; 3]));
    let pad = |v: [usize; 3]| {
        let [x, y, z] = v.map(|value| u32::try_from(value).unwrap_or(u32::MAX));
        [x, y, z, 0]
    };
    out.extend_from_slice(bytes_of(&Bounds {
        lo: pad(lo),
        hi: pad(hi),
    }));
}

// All float-to-index casts are preceded by finite source validation and
// clamping to the exact cluster range. The result is never an array bound.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "validated finite coordinates are clamped into a small exact integer range"
)]
fn grid_index(value: f32, axis: usize) -> usize {
    let extent = if axis == 2 { 1.0 } else { 2.0 };
    let shifted = if axis == 2 { value } else { value + 1.0 };
    let divisions = [X, Y, Z][axis];
    ((shifted / extent * divisions as f32)
        .floor()
        .clamp(0.0, (divisions - 1) as f32)) as usize
}

fn bounds(light: SyntheticPointLight, view: &SyntheticView) -> Option<([usize; 3], [usize; 3])> {
    match view.projection() {
        Projection::OrthographicFixture => bounds_orthographic(light),
        Projection::Perspective {
            view,
            fx,
            fy,
            near,
            far,
        } => bounds_perspective(light, view, fx, fy, near, far),
    }
}

fn bounds_orthographic(light: SyntheticPointLight) -> Option<([usize; 3], [usize; 3])> {
    if !intersects_view(light) {
        return None;
    }
    if light.position[0] + light.radius < -1.0
        || light.position[0] - light.radius > 1.0
        || light.position[1] + light.radius < -1.0
        || light.position[1] - light.radius > 1.0
        || light.position[2] + light.radius < 0.0
        || light.position[2] - light.radius > 1.0
    {
        return None;
    }
    let mut lo = [0; 3];
    let mut hi = [0; 3];
    for axis in 0..3 {
        lo[axis] = grid_index(light.position[axis] - light.radius, axis);
        hi[axis] = grid_index(light.position[axis] + light.radius, axis);
    }
    Some((lo, hi))
}

// Conservative projected sphere bounds. If it crosses the near plane, all XY
// columns are included. False-positive cells cost shading; a false negative
// would make a local light disappear, so this first tier favors coverage.
fn bounds_perspective(
    light: SyntheticPointLight,
    view: glam::Mat4,
    fx: f32,
    fy: f32,
    near: f32,
    far: f32,
) -> Option<([usize; 3], [usize; 3])> {
    let (centre, radius) = light.reach();
    let p = view.transform_point3(Vec3::from_array(centre));
    let depth = -p.z;
    let near_depth = depth - radius;
    let far_depth = depth + radius;
    if far_depth < near || near_depth > far {
        return None;
    }
    let z_lo = depth_index(near_depth.max(near), near, far);
    let z_hi = depth_index(far_depth.min(far), near, far);
    if near_depth <= near {
        return Some(([0, 0, z_lo], [X - 1, Y - 1, z_hi]));
    }
    let (x_lo, x_hi) = projected_axis(p.x, radius, near_depth, far_depth, fx);
    let (y_lo, y_hi) = projected_axis(p.y, radius, near_depth, far_depth, fy);
    if x_hi < -1.0 || x_lo > 1.0 || y_hi < -1.0 || y_lo > 1.0 {
        return None;
    }
    Some((
        [ndc_index(x_lo, X), ndc_index(y_lo, Y), z_lo],
        [ndc_index(x_hi, X), ndc_index(y_hi, Y), z_hi],
    ))
}

fn projected_axis(
    center: f32,
    radius: f32,
    near_depth: f32,
    far_depth: f32,
    focal: f32,
) -> (f32, f32) {
    let a = (center - radius) * focal;
    let b = (center + radius) * focal;
    let values = [a / near_depth, a / far_depth, b / near_depth, b / far_depth];
    (
        values.into_iter().fold(f32::INFINITY, f32::min),
        values.into_iter().fold(f32::NEG_INFINITY, f32::max),
    )
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "finite projected coordinate is clamped to a small cluster axis"
)]
fn ndc_index(value: f32, cells: usize) -> usize {
    ((value.midpoint(1.0) * cells as f32)
        .floor()
        .clamp(0.0, (cells - 1) as f32)) as usize
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "finite positive depth is clamped to a small cluster axis"
)]
fn depth_index(depth: f32, near: f32, far: f32) -> usize {
    ((depth / near).ln() / (far / near).ln() * Z as f32)
        .floor()
        .clamp(0.0, (Z - 1) as f32) as usize
}

fn axis_distance(center: f32, low: f32, high: f32) -> f32 {
    (low - center).max(0.0).max(center - high)
}

fn intersects_view(light: SyntheticPointLight) -> bool {
    let squared = (0..3)
        .map(|axis| {
            let low = if axis == 2 { 0.0 } else { -1.0 };
            axis_distance(light.position[axis], low, 1.0).powi(2)
        })
        .sum::<f32>();
    squared <= light.radius * light.radius
}

fn intersects(light: SyntheticPointLight, x: usize, y: usize, z: usize) -> bool {
    let low = [
        -1.0 + 2.0 * x as f32 / X as f32,
        -1.0 + 2.0 * y as f32 / Y as f32,
        z as f32 / Z as f32,
    ];
    let high = [
        -1.0 + 2.0 * (x + 1) as f32 / X as f32,
        -1.0 + 2.0 * (y + 1) as f32 / Y as f32,
        (z + 1) as f32 / Z as f32,
    ];
    let squared = (0..3)
        .map(|axis| axis_distance(light.position[axis], low[axis], high[axis]).powi(2))
        .sum::<f32>();
    squared <= light.radius * light.radius
}

fn score(
    position: [f32; 3],
    intensity: f32,
    x: usize,
    y: usize,
    z: usize,
    geometry: &ScoreGeometry,
) -> f32 {
    let center = geometry.center(x, y, z);
    let squared = (0..3)
        .map(|axis| (center[axis] - position[axis]).powi(2))
        .sum::<f32>();
    intensity / squared.max(0.0001)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lamp_jumps_when_it_is_switched_and_not_as_it_is_carried_or_sorted_anew() {
        let at = |x: f32, z: f32, light: f32| SyntheticPointLight {
            position: [x, 2.0, z],
            radius: 5.0,
            candela: [light; 3],
            cone: None,
            body: [[0.0; 3]; 3],
            carried: None,
        };
        let lamp = |x, light| at(x, 0.0, light);
        let view = SyntheticView::perspective(
            [4.5, 2.0, 20.0],
            [4.5, 2.0, 0.0],
            [0.0, 1.0, 0.0],
            1.0,
            1.0,
            0.1,
            100.0,
        )
        .unwrap();
        let mut last = Vec::new();
        let mut reached = |lamps: &[SyntheticPointLight]| jumped(&mut last, lamps, &view);
        assert!(reached(&[lamp(0.0, 4.0), lamp(9.0, 4.0)])[2] > 0.0);
        let mut jumped = |lamps: &[SyntheticPointLight]| reached(lamps)[2] > 0.0;
        assert!(!jumped(&[lamp(9.0, 4.0), lamp(0.0, 4.0)]));
        assert!(
            !jumped(&[lamp(9.1, 3.0), lamp(0.0, 4.4)]),
            "carried, dimmed"
        );
        assert!(jumped(&[lamp(9.1, 0.0), lamp(0.0, 4.4)]), "off");
        assert!(!jumped(&[lamp(9.1, 0.0), lamp(0.0, 4.4)]), "it stays off");
        assert!(jumped(&[lamp(9.1, 3.0), lamp(0.0, 4.4)]), "on");
        assert!(jumped(&[lamp(0.0, 4.4)]), "gone");
        let behind = |light| at(4.5, 40.0, light);
        assert!(
            !jumped(&[lamp(0.0, 4.4), behind(9.0)]) && !jumped(&[behind(0.0), lamp(0.0, 4.4)]),
            "one behind the camera lights nothing in the picture"
        );
        // One 70 m away on the right, a little above the middle.
        let [left, top, right, bottom] = reached(&[at(24.5, -50.0, 4.0)]);
        assert!(left < 0.3 && right > 0.7, "the one near by goes too");
        assert!(top < 0.3 && bottom > 0.7);
        let [left, top, right, bottom] = reached(&[at(24.5, -50.0, 0.0)]);
        assert!(0.5 < left && left < 0.76 && 0.76 < right && right < 0.95);
        assert!(0.3 < top && top < 0.5 && 0.5 < bottom && bottom < 0.7);
    }

    /// A narrow cone takes its cells from the sphere round the cone, not from its whole reach.
    #[test]
    fn a_cone_lights_the_cells_in_front_of_it() {
        let view = SyntheticView::perspective(
            [0.0; 3],
            [0.0, 0.0, -1.0],
            [0.0, 1.0, 0.0],
            1.0,
            1.0,
            0.1,
            100.0,
        )
        .expect("view");
        let lamp = SyntheticPointLight {
            position: [0.0, 0.0, -10.0],
            radius: 8.0,
            candela: [100.0; 3],
            ..SyntheticPointLight::DARK
        };
        let ahead = SyntheticPointLight {
            cone: Some(LightCone {
                direction: [0.0, 0.0, -1.0],
                inner: 0.2,
                outer: 0.4,
            }),
            ..lamp
        };
        let ([.., near], _) = bounds(lamp, &view).expect("in view");
        let ([.., start], _) = bounds(ahead, &view).expect("in view");
        assert!(start > near, "{start} past {near}");
        let lane = ahead.cone.expect("cone").lane();
        let beam = |angle: f32| {
            let from_light = [angle.sin(), 0.0, -angle.cos()];
            lane[3]
                + (0..3)
                    .map(|axis| lane[axis] * from_light[axis])
                    .sum::<f32>()
        };
        assert!((beam(0.2) - 1.0).abs() < 1e-4 && beam(0.4).abs() < 1e-4 && beam(1.0) < 0.0);
        let mut table = ClusterTable::build(&[ahead], &view).expect("table");
        for cone in [
            LightCone {
                direction: [0.0; 3],
                inner: 0.2,
                outer: 0.4,
            },
            LightCone {
                direction: [0.0, 1.0, 0.0],
                inner: 0.4,
                outer: 0.4,
            },
        ] {
            let refused = SyntheticPointLight {
                cone: Some(cone),
                ..lamp
            };
            assert!(table.rebuild(&[refused], &view).is_err());
        }
    }

    #[test]
    fn empty_table_has_no_references() {
        let view = SyntheticView::default();
        let table = ClusterTable::build(&[], &view).expect("empty table");
        assert_eq!(table.heads.len(), 8);
        assert_eq!(table.indices.len(), 4);
        assert!(table.heads.iter().all(|byte| *byte == 0));
        let disabled = ClusterTable::build(
            &[SyntheticPointLight {
                position: [0.0, 0.0, 0.5],
                radius: 1.0,
                candela: [0.0; 3],
                ..SyntheticPointLight::DARK
            }],
            &view,
        )
        .expect("disabled source");
        assert_eq!(disabled.heads.len(), 8);
        assert_eq!(disabled.indices.len(), 4);
        let offscreen = ClusterTable::build(
            &[SyntheticPointLight {
                position: [4.0, 4.0, 4.0],
                radius: 0.5,
                candela: [10.0; 3],
                ..SyntheticPointLight::DARK
            }],
            &view,
        )
        .expect("offscreen source");
        assert!(!offscreen.active);
        assert_eq!(offscreen.heads.len(), 8);
    }

    #[test]
    fn overlapping_sources_are_bounded_and_diagnosed() {
        let mut lights = vec![
            SyntheticPointLight {
                position: [0.0, 0.0, 0.5],
                radius: 0.5,
                candela: [1.0; 3],
                ..SyntheticPointLight::DARK
            };
            CAPACITY + 1
        ];
        lights[CAPACITY].candela = [100.0; 3];
        let table = ClusterTable::build(&lights, &SyntheticView::default()).expect("overlap");
        assert!(table.dropped_references > 0);
        let mut strong_retained = false;
        for head in table.heads.as_chunks::<8>().0 {
            let offset = u32::from_le_bytes(head[..4].try_into().expect("offset"));
            let count = u32::from_le_bytes(head[4..8].try_into().expect("count"));
            assert!(count <= u32::try_from(CAPACITY).expect("small capacity"));
            let offset = usize::try_from(offset).expect("small offset") * 4;
            let count = usize::try_from(count).expect("small count");
            strong_retained |= table.indices[offset..offset + count * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .any(|item| u32::from_le_bytes(*item) == u32::try_from(CAPACITY).unwrap());
        }
        assert!(strong_retained, "strongest source must survive overflow");
    }

    #[test]
    fn a_cell_holds_every_lamp_a_scene_may_show() {
        let view = SyntheticView::perspective(
            [0.0, 1.0, 0.0],
            [0.0, 0.0, -4.0],
            [0.0, 1.0, 0.0],
            1.0,
            1.6,
            0.1,
            1000.0,
        )
        .expect("view");
        let lights: Vec<_> = (0..CAPACITY)
            .map(|at| SyntheticPointLight {
                position: [(at % 16) as f32 * 0.1, 1.0, -4.0 - (at / 16) as f32 * 0.1],
                radius: 12.0,
                candela: [10.0; 3],
                ..SyntheticPointLight::DARK
            })
            .collect();
        for count in [64, CAPACITY] {
            let table = ClusterTable::build(&lights[..count], &view).expect("a crowd");
            assert_eq!(table.dropped_references, 0);
            let fullest = table.lens.iter().max().expect("cells");
            assert_eq!(usize::from(*fullest), count);
            let [_, _, indices] = table.byte_capacities();
            assert!(table.indices.len() <= indices);
        }
    }

    #[test]
    fn rebuilt_overflow_matches_fresh_view_without_old_references() {
        let mut lights = vec![
            SyntheticPointLight {
                position: [0.0, 0.0, 0.5],
                radius: 0.5,
                candela: [1.0; 3],
                ..SyntheticPointLight::DARK
            };
            CAPACITY + 1
        ];
        let view = SyntheticView::default();
        let mut reused = ClusterTable::build(&lights, &view).expect("first view");
        lights[0].position = [4.0; 3];
        lights[CAPACITY].candela = [100.0; 3];
        reused.rebuild(&lights, &view).expect("changed view");
        let fresh = ClusterTable::build(&lights, &view).expect("fresh reference");
        assert_eq!(reused.lights, fresh.lights);
        assert_eq!(reused.heads, fresh.heads);
        assert_eq!(reused.indices, fresh.indices);
        assert_eq!(reused.dropped_references, fresh.dropped_references);
    }

    #[test]
    fn initially_dark_light_activates_without_growing_cpu_buffers() {
        let mut light = SyntheticPointLight {
            position: [0.0, 0.0, 0.5],
            radius: 0.5,
            candela: [0.0; 3],
            ..SyntheticPointLight::DARK
        };
        let view = SyntheticView::default();
        let mut table = ClusterTable::build(&[light], &view).expect("dark prepare");
        let capacities = [
            table.lens.capacity(),
            table.candidates.capacity(),
            table.lights.capacity(),
            table.heads.capacity(),
            table.indices.capacity(),
        ];
        light.candela = [10.0; 3];
        table.rebuild(&[light], &view).expect("activate light");
        assert!(table.active);
        assert_eq!(
            capacities,
            [
                table.lens.capacity(),
                table.candidates.capacity(),
                table.lights.capacity(),
                table.heads.capacity(),
                table.indices.capacity(),
            ]
        );
    }

    #[test]
    fn gpu_bounds_repack_has_fixed_capacity_and_counts_excess_sources() {
        let view = SyntheticView::default();
        let mut light = SyntheticPointLight {
            position: [0.0, 0.0, 0.5],
            radius: 0.5,
            candela: [0.0; 3],
            ..SyntheticPointLight::DARK
        };
        let mut table = ClusterTable::build_gpu(&[light], &view).expect("GPU source");
        assert!(table.lens.is_empty() && table.candidates.is_empty());
        assert_eq!(table.bounds.len(), 32);
        assert_eq!(table.heads.len(), 8);
        light.candela = [2.0; 3];
        table
            .repack_gpu(&[light, light], &view)
            .expect("bounded frame");
        assert_eq!(table.dropped_sources, 1);
        assert!(table.active);
        assert_eq!(table.lights.len(), size_of::<LocalSource>());
        assert_eq!(table.bounds.len(), 32);
        assert_ne!(table.bounds[..4], u32::MAX.to_le_bytes());
    }

    #[test]
    fn shrinking_gpu_table_keeps_a_zero_source_and_invalid_bounds_in_the_vacated_slot() {
        let view = SyntheticView::default();
        let light = SyntheticPointLight {
            position: [0.0, 0.0, 0.5],
            radius: 0.5,
            candela: [2.0; 3],
            ..SyntheticPointLight::DARK
        };
        let mut table = ClusterTable::build_gpu(&[light, light], &view).expect("two sources");
        table.repack_gpu(&[light], &view).expect("one source");
        assert_eq!(table.lights.len(), 2 * size_of::<LocalSource>());
        assert_eq!(table.bounds.len(), 2 * size_of::<Bounds>());
        assert_eq!(
            &table.lights[size_of::<LocalSource>()..],
            bytes_of(&LocalSource::zeroed())
        );
        let bounds = bytemuck::pod_read_unaligned::<Bounds>(&table.bounds[size_of::<Bounds>()..]);
        assert_eq!(bounds.lo, [u32::MAX, u32::MAX, u32::MAX, 0]);
        assert_eq!(bounds.hi, [0; 4]);
    }

    #[test]
    fn a_hit_is_lit_by_the_lamps_that_matter_most_from_the_camera() {
        let lamp = |z: u8| SyntheticPointLight {
            position: [0.0, 0.0, f32::from(z)],
            radius: 5.0,
            candela: [10.0; 3],
            body: [[0.1, 0.0, 0.0], [0.0, 0.5, 0.0], [0.0, 0.0, 0.1]],
            ..SyntheticPointLight::DARK
        };
        let mut lights: Vec<_> = (0..20).rev().map(lamp).collect();
        lights.push(SyntheticPointLight::DARK);
        let (packed, count) = hit_lamps(&lights, Vec3::ZERO);
        assert_eq!(count, 16);
        let mut away: Vec<_> = packed.iter().step_by(6).map(|lane| lane[2]).collect();
        away.sort_by(f32::total_cmp);
        assert_eq!(away, (0..16_u8).map(f32::from).collect::<Vec<_>>());
        assert_eq!(packed[1], [10.0, 10.0, 10.0, 0.0]);
        for (lane, half) in [(3, 0.1), (4, 0.5), (5, 0.1)] {
            let face = packed[lane][lane - 3] * half;
            assert!((face - 1.0).abs() < 1e-5, "one at each face: {face}");
        }
        assert_eq!(hit_lamps(&[SyntheticPointLight::DARK], Vec3::ZERO).1, 0);
    }

    #[test]
    fn a_body_is_a_point_or_a_whole_box() {
        let light = |body| SyntheticPointLight {
            body,
            ..SyntheticPointLight::DARK
        };
        assert!(validate(light([[0.0; 3]; 3])).is_ok());
        assert_eq!(light([[0.0; 3]; 3]).body_lanes(), [[0.0; 4]; 3]);
        let tube = [[0.03, 0.0, 0.0], [0.0, 0.03, 0.0], [0.0, 0.0, 0.75]];
        assert!(validate(light(tube)).is_ok());
        let mut flat = tube;
        flat[1] = [0.0; 3];
        assert!(validate(light(flat)).is_err());
        flat[1][1] = f32::NAN;
        assert!(validate(light(flat)).is_err());
    }

    #[test]
    fn malformed_light_refuses_before_gpu_preparation() {
        let light = SyntheticPointLight {
            position: [f32::NAN, 0.0, 0.5],
            radius: 1.0,
            candela: [1.0; 3],
            ..SyntheticPointLight::DARK
        };
        assert!(matches!(
            ClusterTable::build(&[light], &SyntheticView::default()),
            Err(RenderError::InvalidLighting)
        ));
    }

    #[test]
    fn perspective_translated_camera_keeps_strong_nearby_light_on_overflow() {
        let view = SyntheticView::perspective(
            [100.0, 0.0, 2.0],
            [100.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            1.0,
            1.0,
            0.1,
            20.0,
        )
        .expect("translated view");
        let mut lights = vec![
            SyntheticPointLight {
                position: [0.0, 0.0, 1.0],
                radius: 128.0,
                candela: [1.0; 3],
                ..SyntheticPointLight::DARK
            };
            CAPACITY
        ];
        lights.push(SyntheticPointLight {
            position: [100.0, 0.0, 1.0],
            radius: 1.0,
            candela: [100.0; 3],
            ..SyntheticPointLight::DARK
        });
        let table = ClusterTable::build(&lights, &view).expect("valid clustered view");
        assert!(table.dropped_references > 0);
        let slot = (depth_index(1.0, 0.1, 20.0) * Y + Y / 2) * X + X / 2;
        let head = &table.heads[slot * 8..slot * 8 + 8];
        let offset = u32::from_le_bytes(head[..4].try_into().expect("offset")) as usize;
        let count = u32::from_le_bytes(head[4..].try_into().expect("count")) as usize;
        assert_eq!(count, CAPACITY);
        assert!(
            table.indices[offset * 4..(offset + count) * 4]
                .as_chunks::<4>()
                .0
                .iter()
                .any(|item| {
                    u32::from_le_bytes(*item) == u32::try_from(CAPACITY).expect("small capacity")
                })
        );
    }

    #[test]
    fn perspective_bounds_cover_translated_rotated_and_near_plane_samples() {
        let cases = [
            ([5.0, 1.0, 5.0], [0.0, 0.0, 0.0], [0.1, 0.0, 0.2], 0.4),
            ([0.0, 0.0, 2.0], [0.0, 0.0, 0.0], [0.0, 0.0, 1.85], 0.2),
        ];
        for (eye, target, position, radius) in cases {
            let camera =
                SyntheticView::perspective(eye, target, [0.0, 1.0, 0.0], 1.0, 1.0, 0.1, 20.0)
                    .expect("camera");
            let light = SyntheticPointLight {
                position,
                radius,
                candela: [1.0; 3],
                ..SyntheticPointLight::DARK
            };
            let (lo, hi) = bounds(light, &camera).expect("visible sphere");
            let Projection::Perspective {
                view,
                fx,
                fy,
                near,
                far,
            } = camera.projection()
            else {
                panic!("perspective fixture");
            };
            let p = view.transform_point3(Vec3::from_array(position));
            let d = -p.z;
            let cell = [
                ndc_index(p.x * fx / d, X),
                ndc_index(p.y * fy / d, Y),
                depth_index(d, near, far),
            ];
            assert!((0..3).all(|axis| (lo[axis]..=hi[axis]).contains(&cell[axis])));
        }
    }
}
