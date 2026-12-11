//! The clearing's published ground: the flat floor, the ground course's mesh and the shore's as
//! SIM-3D fixed collision. The world commits each animal's move over it with SIM-3D's kinematic move, and
//! `thrum-animation` asks it for the height and normal under each foot.
use std::sync::{Arc, OnceLock};

use thrum_asset_gpu::{Ground, GroundHit};
use thrum_core::profile::Number;
use thrum_sim3d::{FixedLevel, MeshPlacement, MeshSource, PieceBuilder, RayMode, Vector3};

/// The course: the vertex and index buffers of `assets/course.gltf`, which `generate.py` writes,
/// so the collision is the mesh drawn.
const COURSE: &[u8] = include_bytes!("../assets/course.bin");
/// Vertices of the course: a grid of 182 columns (the step's doubled) and 81 rows.
const VERTICES: usize = 182 * 81;
/// Triangles of the course.
const TRIANGLES: usize = 181 * 80 * 2;
/// The shore beside the pool (ANIMATION WP8): `assets/shore.gltf`'s buffers, a grid of 41 columns
/// and 51 rows, the slope an animal lies down on.
const SHORE: &[u8] = include_bytes!("../assets/shore.bin");
const SHORE_VERTICES: usize = 41 * 51;
const SHORE_TRIANGLES: usize = 40 * 50 * 2;

/// The fixed-collision layer of the course, which the animals' moves meet.
pub(super) const COURSE_LAYER: u8 = 0;
/// The fixed-collision layer of the floor around the course, which the feet also stand on.
const FLOOR_LAYER: u8 = 1;
/// Both layers, as the feet ask for the ground.
const GROUND_LAYERS: u64 = 0b11;

/// The walkable slope and climbable step of the clearing's kinematic move: the ground range
/// ANIMATION's design names until NAVIGATION names a nav agent.
pub(super) const SLOPE_LIMIT_DEGREES: f32 = 40.0;
/// Highest step the move climbs, in metres. The course's step is 0.12 m.
pub(super) const STEP_HEIGHT: f32 = 0.2;
/// Furthest the move follows the ground down in one tick, in metres.
pub(super) const SNAP_DISTANCE: f32 = 0.3;

pub(super) fn number(value: f32) -> Number {
    Number::literal(value)
}

pub(super) fn value(number: Number) -> f32 {
    f32::from_bits(number.to_bits())
}

pub(super) fn vector(v: [f32; 3]) -> Vector3 {
    Vector3::new(number(v[0]), number(v[1]), number(v[2]))
}

fn unvector(v: Vector3) -> [f32; 3] {
    [value(v.x), value(v.y), value(v.z)]
}

/// A generated mesh's collision from its buffer: `vertices` positions, then `triangles` of three
/// indices each.
#[expect(clippy::expect_used, reason = "the meshes are generated, checked data")]
fn mesh(bytes: &[u8], vertices: usize, triangles: usize) -> MeshSource {
    let indices_at = vertices * 12;
    assert!(
        bytes.len() >= indices_at + triangles * 12,
        "a ground buffer is shorter than its mesh"
    );
    let word = |at: usize| [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
    let corners = (0..vertices)
        .map(|v| {
            let at = v * 12;
            vector([0, 4, 8].map(|o| f32::from_le_bytes(word(at + o))))
        })
        .collect();
    let triangles = (0..triangles)
        .map(|t| {
            let at = indices_at + t * 12;
            [0, 4, 8].map(|o| u32::from_le_bytes(word(at + o)))
        })
        .collect();
    MeshSource::new(corners, triangles).expect("a ground mesh")
}

/// The clearing's fixed collision, assembled once.
#[expect(clippy::expect_used, reason = "the course is generated, checked data")]
pub(super) fn level() -> &'static FixedLevel {
    static LEVEL: OnceLock<FixedLevel> = OnceLock::new();
    LEVEL.get_or_init(|| {
        let mut builder = PieceBuilder::default();
        let floor = builder
            .solid_box(
                FLOOR_LAYER,
                vector([0.0, -0.5, 0.0]),
                [
                    vector([80.0, 0.0, 0.0]),
                    vector([0.0, 0.5, 0.0]),
                    vector([0.0, 0.0, 80.0]),
                ],
            )
            .expect("the floor box");
        let course = builder
            .mesh(
                COURSE_LAYER,
                &mesh(COURSE, VERTICES, TRIANGLES),
                MeshPlacement::IDENTITY,
            )
            .expect("the course");
        let shore = builder
            .mesh(
                COURSE_LAYER,
                &mesh(SHORE, SHORE_VERTICES, SHORE_TRIANGLES),
                MeshPlacement::IDENTITY,
            )
            .expect("the shore");
        FixedLevel::assemble(&[floor, course, shore])
    })
}

/// The published ground the animals stand on, as `thrum-animation` asks for it.
pub(super) struct ClearingGround;

impl Ground for ClearingGround {
    fn probe(&self, x: f32, z: f32, top: f32) -> Option<GroundHit> {
        let mut hits = Vec::with_capacity(1);
        let depth = top + 4.0;
        level()
            .ray(
                vector([x, top, z]),
                vector([0.0, -depth, 0.0]),
                GROUND_LAYERS,
                RayMode::First,
                &mut hits,
            )
            .ok()?;
        hits.first().map(|hit| {
            let normal = unvector(hit.hit.normal);
            GroundHit {
                height: value(hit.hit.point.y),
                normal: normal.into(),
            }
        })
    }
}

/// The ground as the skinned draw holds it.
pub(super) fn shared() -> Arc<dyn Ground> {
    Arc::new(ClearingGround)
}

/// Height of the first ground under world `(x, z)`, or the floor's.
pub(super) fn height(x: f32, z: f32) -> f32 {
    level()
        .ground_height(number(x), number(z), GROUND_LAYERS)
        .ok()
        .flatten()
        .map_or(0.0, value)
}
