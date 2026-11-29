use thrum_core::profile::Number as N;
use thrum_sim3d::{
    CONTACT_TOLERANCE_DENOMINATOR, FixedLevel, Heightfield, MOVE_SKIN_DENOMINATOR, MoveResult,
    MoveSurface, MoveTarget, RayMode, Surface, Vector3 as V,
};

use crate::level::{GATE, LANES, LOWER, RAMP, STEP, TERRAIN, WALL, n, ramp_corners, rise, v};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Observations {
    pub movement: [[bool; 5]; 3],
    pub terrain_ray: bool,
    pub mesh_ray: bool,
    pub gate_ray: bool,
    pub ray_words: [[u32; 2]; 3],
    pub parallel_jobs: usize,
}

fn tolerance() -> N {
    N::ONE / n(CONTACT_TOLERANCE_DENOMINATOR)
}
fn skin() -> N {
    N::ONE / n(MOVE_SKIN_DENOMINATOR)
}
fn radius() -> N {
    N::ONE / n(2)
}

fn inside(value: N, low: N, high: N) -> bool {
    value - low > tolerance() && high - value > tolerance()
}
fn within_skin(clearance: N) -> bool {
    clearance >= -tolerance() && clearance <= skin()
}

fn triangle_interior(point: V, corners: [V; 3]) -> bool {
    let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
    let normal = normal / normal.length();
    [0, 1, 2].into_iter().all(|i| {
        let edge = corners[(i + 1) % 3] - corners[i];
        edge.cross(point - corners[i]).dot(normal) / edge.length() > tolerance()
    })
}

fn fixed(surface: MoveSurface, piece: usize) -> bool {
    matches!(surface.target, MoveTarget::Fixed(id) if id.piece == piece)
}

fn stand_on(result: &MoveResult, piece: usize, height: N, start_x: i32, end_x: i32) -> bool {
    let face_interior =
        |point: V| inside(point.x, n(start_x), n(end_x)) && inside(point.z, n(-20), n(20));
    within_skin(result.end.y - radius() - height)
        && face_interior(result.end)
        && result
            .resting
            .floor
            .is_some_and(|floor| fixed(floor, piece) && face_interior(floor.point))
}

pub(super) fn movement(
    kind: usize,
    start: V,
    motion: V,
    result: &MoveResult,
    terrain: &Heightfield,
) -> [bool; 5] {
    let [lane, wall] = [LANES[kind], LANES[kind] + 2];
    let wall_clearance = |anchor: V| within_skin(n(wall) - (anchor.z + radius()));
    let wall_contact = result.resting.wall.is_some_and(|surface| {
        fixed(surface, WALL + kind)
            && (surface.point.z - n(wall)).abs() <= tolerance()
            && inside(surface.point.x, n(4), n(12))
            && inside(surface.point.y, n(-1), n(3))
    }) && wall_clearance(result.end);
    let into_wall = motion.z > N::ONE && result.end.z < start.z + motion.z - N::ONE;
    let start_on_terrain = terrain
        .triangles()
        .any(|corners| triangle_interior(start, corners));
    let climb = start_on_terrain
        && within_skin(start.y - radius())
        && motion.x > N::ONE
        && result.end.y - start.y > rise() - skin()
        && stand_on(result, STEP, rise(), 0, 4);
    let stop = wall_contact
        && into_wall
        && result.blocked
        && motion.x == N::ZERO
        && (result.end.x - start.x).abs() <= tolerance();
    let slide = wall_contact
        && into_wall
        && result.blocked
        && wall_clearance(start)
        && inside(start.z, n(lane - 2), n(wall))
        && motion.x > N::ONE
        && result.end.x - start.x >= motion.x - tolerance();
    let steep = result.blocked
        && motion.x > N::ONE
        && result.end.x < start.x + motion.x - N::ONE
        && result.contacts().any(|contact| {
            let surface = contact.surface;
            fixed(surface, RAMP)
                && surface.class == Surface::Wall
                && (surface.normal.y - n(3) / n(5)).abs() <= tolerance()
                && triangle_interior(surface.point, ramp_corners())
        });
    let snap = inside(start.x, N::ZERO, n(4))
        && inside(start.z, n(-20), n(20))
        && within_skin(start.y - radius() - rise())
        && motion.x > N::ONE
        && result.legs().iter().any(|leg| {
            leg.start.x == leg.end.x
                && leg.start.z == leg.end.z
                && leg.end_time > leg.start_time
                && leg.start.y - leg.end.y > rise() - skin()
                && inside(leg.end.x, n(4), n(16))
        })
        && stand_on(result, LOWER, N::ZERO, 4, 16);
    [climb, stop, slide, steep, snap]
}

pub(super) fn fixed_probes(level: &FixedLevel, terrain: &Heightfield) -> Observations {
    let mut observations = Observations::default();
    let mut hits = Vec::new();
    for (i, (point, target)) in [
        (v(-3, 10, -13), TERRAIN),
        (v(15, 10, 0), RAMP),
        (v(-8, 10, 4) + v(1, 0, 2) / n(4), GATE),
    ]
    .into_iter()
    .enumerate()
    {
        level
            .ray(point, v(0, -12, 0), 1, RayMode::First, &mut hits)
            .expect("level ray");
        if let Some(entry) = hits.first() {
            observations.ray_words[i] = [
                u32::try_from(entry.id.piece).expect("small piece ID") + 1,
                entry.hit.point.y.to_bits(),
            ];
            if entry.id.piece == target {
                let hit = entry.hit.point;
                match target {
                    TERRAIN => {
                        observations.terrain_ray = entry
                            .id
                            .triangle
                            .and_then(|id| terrain.triangles().nth(id))
                            .is_some_and(|corners| triangle_interior(hit, corners));
                    }
                    RAMP => observations.mesh_ray = triangle_interior(hit, ramp_corners()),
                    GATE => {
                        observations.gate_ray = inside(hit.x, n(-9), n(-7))
                            && inside(hit.z, n(2), n(6))
                            && (hit.y - n(2)).abs() <= tolerance();
                    }
                    _ => unreachable!("known ray target"),
                }
            }
        }
    }
    observations
}
