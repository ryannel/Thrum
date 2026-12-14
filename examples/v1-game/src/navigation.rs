//! The proving ground's navigation selection: the valley's heightfield piece
//! with a solid piece at each bank boulder, a stand of posts, the fallen-log
//! gate and a piece only navigation sees over the deep river.
//!
//! The selection assembles its own fixed level. What
//! [`crate::ForestValley::collision`] returns never changes, so no other
//! selection sees a difference.

use thrum_core::profile::Number;
use thrum_nav::{NavAgent, NavBox, NavLevel};
use thrum_sim3d::{FixedLevel, Heightfield, Piece, PieceBuilder, Vector3};

use crate::{BankBoulder, RiverDepths};

mod links;
mod routes;
mod store;
mod walk;
pub use links::{
    AFTER_DROP, DROP_GROUND, DROP_LINK, DROP_TOP, JUMP_EAST, JUMP_LINK, JUMP_WEST, KIND_DROP,
    KIND_JUMP, KIND_LADDER, LADDER_FOOT, LADDER_LINK, LADDER_TOP, LINK_ROUTE_ALLOWANCE,
    LINK_SET_OFF, LINK_TILE_ALLOWANCE, LINK_WALKER, LinkValley, LinkWalkCounts, LinkWalker,
    NEAR_BANK, PLATFORM_CENTER,
};
pub use routes::{
    FENCE_GATE, FROM, KEEPER, LEAF_LAYER, MARSH_AREA, ROUTE_ALLOWANCE, RouteCounts, RouteValley,
    RouteWalker, RouteWalkers, SET_OFF, STRAY, TILE_ALLOWANCE, TO, keeper_filter, stray_filter,
};
pub use store::{CookedTiles, NavStoreError, WalkLog, hex, now_ms, tile_places};
pub use walk::{
    ALLOWANCE, NavStoreProbe, NavWalkDriver, prepare, prepare_links, prepare_routes,
    prepare_with_store, selection,
};

/// The bank kit's granite boulder mesh bounds, from
/// `assets/riverbank-kit-source/delivery.json` (`geometry.rock`), local y = 0
/// seated on the ground.
pub const BANK_ROCK_MIN: [f32; 3] = [-1.273_055, -0.535_619_5, -1.644_414_4];
/// See [`BANK_ROCK_MIN`].
pub const BANK_ROCK_MAX: [f32; 3] = [1.382_325_9, 0.719_874, 1.619_306];

/// Where the walker starts: the shoulder of the east ridge.
pub const RIDGE: [f32; 2] = [38.0, 15.0];
/// Where it goes: the east bank beside the deep channel.
pub const RIVERBANK: [f32; 2] = [-13.0, -3.0];

/// The post stand's lowest corner, its lattice spacing and its size.
const STAND_ORIGIN: [f32; 2] = [10.0, -2.0];
const STAND_SPACING: f32 = 3.0;
const STAND_SIZE: [u32; 2] = [8, 8];
/// A tree trunk's half width.
const POST_HALF: f32 = 0.25;
const POST_HEIGHT: f32 = 3.0;

/// The fallen log's middle, its turn about +y and its half length and radius.
const GATE_AT: [f32; 2] = [7.5, 2.0];
const GATE_YAW_DEGREES: f64 = 90.0;
const GATE_HALF_LENGTH: f32 = 3.0;
const GATE_RADIUS: f32 = 0.4;

/// A solid oriented box of the selection, as built and as drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SolidBox {
    /// Middle of the box.
    pub center: Vector3,
    /// Half edges along the box's three axes.
    pub half_edges: [Vector3; 3],
}

impl SolidBox {
    /// Lowest and highest world corners of the box's bounds.
    #[must_use]
    pub fn bounds(&self) -> (Vector3, Vector3) {
        let mut reach = [Number::ZERO; 3];
        for edge in self.half_edges {
            reach[0] = reach[0] + edge.x.abs();
            reach[1] = reach[1] + edge.y.abs();
            reach[2] = reach[2] + edge.z.abs();
        }
        let reach = Vector3::new(reach[0], reach[1], reach[2]);
        (self.center - reach, self.center + reach)
    }

    fn piece(&self, builder: &mut PieceBuilder) -> Result<Piece, NavValleyError> {
        builder
            .solid_box(0, self.center, self.half_edges)
            .map_err(|error| format!("navigation selection box refused: {error:?}").into())
    }
}

/// The valley's crop round the walk, as `tests/fixtures/navigation/` holds it.
pub struct ValleyCrop {
    /// The cropped heightfield packet.
    pub ground: Vec<u8>,
    /// The bank boulders.
    pub boulders: Vec<BankBoulder>,
    /// The solved river's depth over the crop.
    pub depths: RiverDepths,
}

impl ValleyCrop {
    /// Read a crop folder.
    ///
    /// # Errors
    /// Reports a missing or malformed file.
    pub fn read(folder: &std::path::Path) -> Result<Self, NavValleyError> {
        let fail =
            |what: &str, error: &dyn std::fmt::Display| format!("valley crop {what}: {error}");
        let ground = std::fs::read(folder.join("ground.bin")).map_err(|e| fail("ground", &e))?;
        let text =
            std::fs::read_to_string(folder.join("valley.json")).map_err(|e| fail("record", &e))?;
        let record: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| fail("record", &e))?;
        let number = |value: &serde_json::Value| -> Result<f64, NavValleyError> {
            value
                .as_f64()
                .ok_or_else(|| "valley crop: a number is missing".into())
        };
        #[expect(clippy::cast_possible_truncation, reason = "binary32 placements")]
        let triple = |value: &serde_json::Value| -> Result<[f32; 3], NavValleyError> {
            Ok([
                number(&value[0])? as f32,
                number(&value[1])? as f32,
                number(&value[2])? as f32,
            ])
        };
        let mut boulders = Vec::new();
        for b in record["boulders"]
            .as_array()
            .ok_or("valley crop: no boulders")?
        {
            #[expect(clippy::cast_possible_truncation, reason = "binary32 placements")]
            let yaw_degrees = number(&b["yaw_degrees"])? as f32;
            boulders.push(BankBoulder {
                translation: triple(&b["translation"])?,
                yaw_degrees,
                scale: triple(&b["scale"])?,
            });
        }
        let river = &record["river"];
        let size = |axis: usize| -> Result<usize, NavValleyError> {
            river["size"][axis]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .ok_or_else(|| "valley crop: no river size".into())
        };
        let size = [size(0)?, size(1)?];
        let bytes = std::fs::read(folder.join("river.bin")).map_err(|e| fail("river", &e))?;
        let water: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|w| f32::from_le_bytes(*w))
            .collect();
        let count = size[0] * size[1];
        if water.len() != 2 * count {
            return Err("valley crop: river.bin is not depth then level for each node".into());
        }
        Ok(Self {
            ground,
            boulders,
            depths: RiverDepths {
                origin: [number(&river["origin"][0])?, number(&river["origin"][1])?],
                spacing: number(&river["spacing"])?,
                size,
                depth: water[..count].to_vec(),
                level: water[count..].to_vec(),
            },
        })
    }

    /// The heightfield piece of a heightfield packet.
    ///
    /// # Errors
    /// Reports a packet the heightfield refuses.
    pub fn ground_piece(bytes: &[u8]) -> Result<Piece, NavValleyError> {
        let field = Heightfield::decode(bytes).map_err(|e| format!("valley crop ground: {e:?}"))?;
        PieceBuilder::default()
            .heightfield(0, field)
            .map_err(|e| format!("valley crop ground: {e:?}").into())
    }

    /// The navigation selection over the crop, for the walker's nav agent.
    ///
    /// # Errors
    /// As [`NavValley::assemble`].
    pub fn selection(&self) -> Result<NavValley, NavValleyError> {
        NavValley::assemble(
            &Self::ground_piece(&self.ground)?,
            &self.boulders,
            Some(&self.depths),
            &walker(),
        )
    }
}

/// Why the selection could not be assembled or its crop read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavValleyError(String);

impl std::fmt::Display for NavValleyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NavValleyError {}

impl From<String> for NavValleyError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for NavValleyError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

/// The navigation selection's fixed level, in its two gate states, and the
/// pieces only navigation sees.
pub struct NavValley {
    open: FixedLevel,
    closed: FixedLevel,
    /// Deep river, then boulder caps.
    river: Vec<NavBox>,
    boulders: Vec<SolidBox>,
    posts: Vec<SolidBox>,
    gate: SolidBox,
    ridge: Vector3,
    riverbank: Vector3,
}

/// The walker's nav agent: radius 0.5, height 1.8, step 0.3, slopes to 30 degrees.
///
/// # Panics
/// Never: the numbers are valid.
#[must_use]
pub fn walker() -> NavAgent {
    let n = Number::from_i32;
    NavAgent::new(
        n(1) / n(2),
        n(9) / n(5),
        n(3) / n(10),
        n(3).sqrt() / n(2),
        1,
    )
    .expect("a valid nav agent")
}

fn num(value: f32) -> Number {
    Number::literal(value)
}

fn real(value: Number) -> f32 {
    f32::from_bits(value.to_bits())
}

/// Cosine and sine of a turn in degrees, rounded once from double precision,
/// so every target turns a box the same way.
#[expect(clippy::cast_possible_truncation, reason = "rounded once to binary32")]
fn turn(degrees: f64) -> (Number, Number) {
    let radians = degrees.to_radians();
    (num(radians.cos() as f32), num(radians.sin() as f32))
}

/// A box turned about +y the way the cooked draw turns a placement:
/// `Quat::from_rotation_y(-yaw)`.
fn turned_box(center: Vector3, half: [Number; 3], yaw_degrees: f64) -> SolidBox {
    let (cos, sin) = turn(yaw_degrees);
    let zero = Number::ZERO;
    SolidBox {
        center,
        half_edges: [
            Vector3::new(cos * half[0], zero, sin * half[0]),
            Vector3::new(zero, half[1], zero),
            Vector3::new(-(sin * half[2]), zero, cos * half[2]),
        ],
    }
}

/// A whole-number hash for the stand's fixed jitter.
fn jitter(index: u32, salt: u32) -> f32 {
    let mut value = index.wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    value ^= value >> 15;
    value = value.wrapping_mul(0x2c1b_3c6d);
    value ^= value >> 12;
    // Sixteenths from -12 to 12: within 0.75 m of the lattice point, exact in binary32.
    #[expect(clippy::cast_precision_loss, reason = "a whole number below 25")]
    let sixteenths = (value % 25) as f32 - 12.0;
    sixteenths / 16.0
}

impl NavValley {
    /// Assemble the selection from the valley's heightfield piece, its bank
    /// boulders and its solved river depth.
    ///
    /// # Errors
    /// Refuses a boulder, post or log off the ground, and a box the builder refuses.
    pub fn assemble(
        ground: &Piece,
        boulders: &[BankBoulder],
        depths: Option<&RiverDepths>,
        agent: &NavAgent,
    ) -> Result<Self, NavValleyError> {
        let bare = FixedLevel::assemble(std::slice::from_ref(ground));
        let height = |x: f32, z: f32| -> Result<f32, NavValleyError> {
            bare.ground_height(num(x), num(z), 1)
                .map_err(|error| format!("navigation selection height: {error:?}"))?
                .map(real)
                .ok_or_else(|| format!("navigation selection: no ground at ({x}, {z})").into())
        };
        let mut builder = PieceBuilder::default();
        let mut pieces = vec![ground.clone()];

        let rock_half = |axis: usize| (BANK_ROCK_MAX[axis] - BANK_ROCK_MIN[axis]) / 2.0;
        let rock_middle = |axis: usize| f32::midpoint(BANK_ROCK_MAX[axis], BANK_ROCK_MIN[axis]);
        let mut boulder_boxes = Vec::with_capacity(boulders.len());
        for boulder in boulders {
            let scale = boulder.scale;
            let (cos, sin) = turn(f64::from(boulder.yaw_degrees));
            let local = [
                num(rock_middle(0) * scale[0]),
                num(rock_middle(1) * scale[1]),
                num(rock_middle(2) * scale[2]),
            ];
            let at = boulder.translation;
            let center = Vector3::new(
                num(at[0]) + cos * local[0] - sin * local[2],
                num(at[1]) + local[1],
                num(at[2]) + sin * local[0] + cos * local[2],
            );
            let half = [
                num(rock_half(0) * scale[0]),
                num(rock_half(1) * scale[1]),
                num(rock_half(2) * scale[2]),
            ];
            let solid = turned_box(center, half, f64::from(boulder.yaw_degrees));
            pieces.push(solid.piece(&mut builder)?);
            boulder_boxes.push(solid);
        }

        let mut posts = Vec::new();
        for iz in 0..STAND_SIZE[1] {
            for ix in 0..STAND_SIZE[0] {
                let index = iz * STAND_SIZE[0] + ix;
                #[expect(clippy::cast_precision_loss, reason = "lattice indices below ten")]
                let x = STAND_ORIGIN[0] + ix as f32 * STAND_SPACING + jitter(index, 1);
                #[expect(clippy::cast_precision_loss, reason = "lattice indices below ten")]
                let z = STAND_ORIGIN[1] + iz as f32 * STAND_SPACING + jitter(index, 2);
                // Seat the post on the lowest ground under its footprint and
                // let it reach its height above the highest.
                let mut low = f32::INFINITY;
                let mut high = f32::NEG_INFINITY;
                for (dx, dz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    let h = height(x + dx * POST_HALF, z + dz * POST_HALF)?;
                    low = low.min(h);
                    high = high.max(h);
                }
                let bottom = low - 0.5;
                let top = high + POST_HEIGHT;
                let solid = turned_box(
                    Vector3::new(num(x), num(f32::midpoint(bottom, top)), num(z)),
                    [num(POST_HALF), num((top - bottom) / 2.0), num(POST_HALF)],
                    0.0,
                );
                pieces.push(solid.piece(&mut builder)?);
                posts.push(solid);
            }
        }

        let gate = {
            let (cos, sin) = turn(GATE_YAW_DEGREES);
            let mut low = f32::INFINITY;
            let mut high = f32::NEG_INFINITY;
            for step in -4_i8..=4 {
                let along = f32::from(step) / 4.0 * GATE_HALF_LENGTH;
                let x = GATE_AT[0] + real(cos) * along;
                let z = GATE_AT[1] + real(sin) * along;
                let h = height(x, z)?;
                low = low.min(h);
                high = high.max(h);
            }
            let bottom = low - GATE_RADIUS;
            let top = high + 2.0 * GATE_RADIUS;
            turned_box(
                Vector3::new(
                    num(GATE_AT[0]),
                    num(f32::midpoint(bottom, top)),
                    num(GATE_AT[1]),
                ),
                [
                    num(GATE_HALF_LENGTH),
                    num((top - bottom) / 2.0),
                    num(GATE_RADIUS),
                ],
                GATE_YAW_DEGREES,
            )
        };
        let open = FixedLevel::assemble(&pieces);
        pieces.push(gate.piece(&mut builder)?);
        let closed = FixedLevel::assemble(&pieces);

        let mut river =
            depths.map_or_else(Vec::new, |depths| deep_water(depths, agent.step_height));
        // A boulder's top is flat and higher than a step: close it, as a real
        // rounded boulder would be, with a thin piece only navigation sees at
        // its top. Ground under the cap's corners is far below it.
        river.extend(boulder_boxes.iter().map(|boulder| {
            let (min, max) = boulder.bounds();
            let skin = num(0.1);
            NavBox {
                min: Vector3::new(min.x, max.y - skin, min.z),
                max: Vector3::new(max.x, max.y + skin, max.z),
            }
        }));
        let ridge = Vector3::new(
            num(RIDGE[0]),
            num(height(RIDGE[0], RIDGE[1])?),
            num(RIDGE[1]),
        );
        let riverbank = Vector3::new(
            num(RIVERBANK[0]),
            num(height(RIVERBANK[0], RIVERBANK[1])?),
            num(RIVERBANK[1]),
        );
        Ok(Self {
            open,
            closed,
            river,
            boulders: boulder_boxes,
            posts,
            gate,
            ridge,
            riverbank,
        })
    }

    /// The level a nav build reads, with the gate open or closed.
    #[must_use]
    pub fn level(&self, gate_closed: bool) -> NavLevel<'_> {
        NavLevel::new(self.fixed(gate_closed)).with_nav_boxes(&self.river)
    }

    /// The selection's fixed collision, with the gate open or closed.
    #[must_use]
    pub fn fixed(&self, gate_closed: bool) -> &FixedLevel {
        if gate_closed {
            &self.closed
        } else {
            &self.open
        }
    }

    /// The pieces only navigation sees: over the deep river, then a thin
    /// cap on each boulder's top.
    #[must_use]
    pub fn closed_to_walkers(&self) -> &[NavBox] {
        &self.river
    }

    /// The solid piece at each bank boulder, in binding order.
    #[must_use]
    pub fn boulders(&self) -> &[SolidBox] {
        &self.boulders
    }

    /// The stand's posts.
    #[must_use]
    pub fn posts(&self) -> &[SolidBox] {
        &self.posts
    }

    /// The fallen log the gate closes with.
    #[must_use]
    pub fn gate(&self) -> SolidBox {
        self.gate
    }

    /// Where the walker starts, on the ground.
    #[must_use]
    pub fn ridge(&self) -> Vector3 {
        self.ridge
    }

    /// Where the walker goes, on the ground.
    #[must_use]
    pub fn riverbank(&self) -> Vector3 {
        self.riverbank
    }
}

/// Boxes over every bed node deeper than `step`, each node's square merged
/// into runs along x and runs of equal runs along z.
fn deep_water(depths: &RiverDepths, step: Number) -> Vec<NavBox> {
    let step = real(step);
    let [nx, nz] = depths.size;
    let deep = |ix: usize, iz: usize| depths.depth[iz * nx + ix] > step;
    // Runs of each row: (first, last) node indices.
    let rows: Vec<Vec<(usize, usize)>> = (0..nz)
        .map(|iz| {
            let mut runs = Vec::new();
            let mut ix = 0;
            while ix < nx {
                if deep(ix, iz) {
                    let first = ix;
                    while ix + 1 < nx && deep(ix + 1, iz) {
                        ix += 1;
                    }
                    runs.push((first, ix));
                }
                ix += 1;
            }
            runs
        })
        .collect();
    let mut boxes = Vec::new();
    let mut taken: Vec<Vec<bool>> = rows.iter().map(|r| vec![false; r.len()]).collect();
    for iz in 0..nz {
        for (k, &run) in rows[iz].iter().enumerate() {
            if taken[iz][k] {
                continue;
            }
            taken[iz][k] = true;
            let mut last = iz;
            while last + 1 < nz {
                match rows[last + 1].iter().position(|r| *r == run) {
                    Some(j) if !taken[last + 1][j] => {
                        taken[last + 1][j] = true;
                        last += 1;
                    }
                    _ => break,
                }
            }
            let mut low = f32::INFINITY;
            let mut high = f32::NEG_INFINITY;
            for row in iz..=last {
                for ix in run.0..=run.1 {
                    let index = row * nx + ix;
                    let level = depths.level[index];
                    low = low.min(level - depths.depth[index]);
                    high = high.max(level);
                }
            }
            let half = depths.spacing / 2.0;
            #[expect(
                clippy::cast_precision_loss,
                reason = "node indices of the bed lattice"
            )]
            #[expect(clippy::cast_possible_truncation, reason = "metres within the valley")]
            let corner = |ix: usize, iz: usize, sign: f64| {
                [
                    (depths.origin[0] + ix as f64 * depths.spacing + sign * half) as f32,
                    (depths.origin[1] + iz as f64 * depths.spacing + sign * half) as f32,
                ]
            };
            let min = corner(run.0, iz, -1.0);
            let max = corner(run.1, last, 1.0);
            boxes.push(NavBox {
                min: Vector3::new(num(min[0]), num(low - 1.0), num(min[1])),
                max: Vector3::new(num(max[0]), num(high + 1.0), num(max[1])),
            });
        }
    }
    boxes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bank_rock_bounds_match_the_delivery_record() {
        let record: serde_json::Value =
            serde_json::from_str(include_str!("../assets/riverbank-kit-source/delivery.json"))
                .expect("delivery record");
        let rock = &record["geometry"]["rock"];
        for (axis, (min, max)) in BANK_ROCK_MIN.iter().zip(BANK_ROCK_MAX).enumerate() {
            #[expect(clippy::cast_possible_truncation, reason = "binary32 constants")]
            let read = |key: &str| rock[key][axis].as_f64().expect("bound") as f32;
            assert!((read("min_m") - min).abs() < 1e-5, "min axis {axis}");
            assert!((read("max_m") - max).abs() < 1e-5, "max axis {axis}");
        }
    }

    #[test]
    fn the_jitter_stays_within_three_quarters_of_a_metre() {
        for index in 0..256 {
            for salt in [1, 2] {
                assert!(jitter(index, salt).abs() <= 0.75);
            }
        }
    }
}
