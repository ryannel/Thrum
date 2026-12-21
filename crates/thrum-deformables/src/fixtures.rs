//! Authoritative WP1 fixtures (pinned strand, hanging patch, squeezed block)
//! and scalable cost-benchmark constructors.

use thrum_core::profile::Number as N;
use thrum_sim3d::{FixedLevel, MeshPlacement, MeshSource, PieceBuilder, Vector3 as V};

use crate::{ConstraintId, DeformableError, DeformableWorld, ParticleId, StepConfig};

fn n(value: i32) -> N {
    N::from_i32(value)
}

/// Number of particles in the WP1 pinned strand fixture.
pub const STRAND_PARTICLES: usize = 32;

/// Number of particles per side in the WP1 hanging patch fixture.
pub const PATCH_SIDE: usize = 16;

/// Number of cells per side in the WP1 squeezed tetrahedral block fixture.
pub const BLOCK_CELLS: usize = 4;

/// Total ticks in the WP1 60 Hz fixture runs.
pub const FIXTURE_TICKS: u32 = 600;

/// Tick at which the block press ends and release begins.
pub const BLOCK_PRESS_TICKS: u32 = 120;

/// Step configuration for the pinned strand fixture.
#[must_use]
pub fn strand_config(substeps: u32) -> StepConfig {
    StepConfig {
        dt: N::ONE / n(60),
        substeps,
        gravity: V::new(N::ZERO, N::literal(-4.0), N::ZERO),
        damping: N::literal(0.15),
        collision_layers: 1,
        friction: N::literal(0.2),
    }
}

/// Step configuration for the hanging patch fixture.
#[must_use]
pub fn patch_config(substeps: u32) -> StepConfig {
    StepConfig {
        dt: N::ONE / n(60),
        substeps,
        gravity: V::new(N::ZERO, N::literal(-4.0), N::ZERO),
        damping: N::literal(0.45),
        collision_layers: 1,
        friction: N::literal(0.35),
    }
}

/// Step configuration for the squeezed block fixture.
#[must_use]
pub fn block_config(substeps: u32) -> StepConfig {
    StepConfig {
        dt: N::ONE / n(60),
        substeps,
        gravity: V::ZERO,
        damping: N::literal(1.5),
        collision_layers: 1,
        friction: N::literal(0.1),
    }
}

/// Build the 32-particle level pinned strand fixture.
///
/// When `reversed` is true, particles and constraints are inserted in reverse order
/// to verify construction-order invariance.
///
/// # Errors
/// Propagates any construction validation error.
pub fn build_strand(reversed: bool) -> Result<(DeformableWorld, FixedLevel), DeformableError> {
    build_strand_sized(STRAND_PARTICLES, reversed)
}

/// Build a level pinned strand with `count` particles (for fixtures and cost runs).
///
/// # Errors
/// Propagates any construction validation error.
///
/// # Panics
/// Panics if `count` exceeds `i32::MAX`.
pub fn build_strand_sized(
    count: usize,
    reversed: bool,
) -> Result<(DeformableWorld, FixedLevel), DeformableError> {
    let mut world = DeformableWorld::new();
    let ds = N::ONE / n(4);
    let mass = N::ONE / n(10);
    let radius = N::ONE / n(32);
    let pin_y = n(16);

    let particle_indices: Vec<usize> = if reversed {
        (0..count).rev().collect()
    } else {
        (0..count).collect()
    };
    for i in particle_indices {
        let i_i32 = i32::try_from(i).expect("particle index fits i32");
        let pos = V::new(n(i_i32) * ds, pin_y, N::ZERO);
        world.add_particle(
            ParticleId(u64::try_from(i).expect("index fits u64") + 1),
            pos,
            V::ZERO,
            mass,
            radius,
        )?;
    }

    let dist_compliance = N::literal(1e-5);
    let bend_compliance = N::literal(1e-4);

    let mut ops: Vec<u64> = Vec::with_capacity(2 * count);
    ops.push(1);
    for i in 0..count.saturating_sub(1) {
        ops.push(100 + u64::try_from(i).expect("index fits u64"));
    }
    for i in 0..count.saturating_sub(2) {
        ops.push(100_000 + u64::try_from(i).expect("index fits u64"));
    }
    if reversed {
        ops.reverse();
    }

    for cid in ops {
        if cid == 1 {
            world.add_pin(
                ConstraintId(1),
                ParticleId(1),
                V::new(N::ZERO, pin_y, N::ZERO),
                N::ZERO,
            )?;
        } else if cid < 100_000 {
            let i = cid - 100;
            world.add_distance(
                ConstraintId(cid),
                [ParticleId(i + 1), ParticleId(i + 2)],
                ds,
                dist_compliance,
            )?;
        } else {
            let i = cid - 100_000;
            world.add_strand_bend(
                ConstraintId(cid),
                [ParticleId(i + 1), ParticleId(i + 2), ParticleId(i + 3)],
                N::ZERO,
                bend_compliance,
            )?;
        }
    }

    let mut builder = PieceBuilder::default();
    let floor = builder.solid_box(
        0,
        V::new(N::ZERO, n(-100), N::ZERO),
        [
            V::new(n(500), N::ZERO, N::ZERO),
            V::new(N::ZERO, N::ONE, N::ZERO),
            V::new(N::ZERO, N::ZERO, n(500)),
        ],
    )?;
    let level = FixedLevel::assemble(&[floor]);
    Ok((world, level))
}

/// Build the 16x16 hanging cloth patch fixture with a triangulated sphere and a box edge.
///
/// # Errors
/// Propagates any construction validation error.
pub fn build_patch(reversed: bool) -> Result<(DeformableWorld, FixedLevel), DeformableError> {
    build_patch_sized(PATCH_SIDE, reversed)
}

/// Build an `nx` by `nx` hanging cloth patch (for fixtures and cost runs).
///
/// # Errors
/// Propagates any construction validation error.
///
/// # Panics
/// Panics if `side` is zero or exceeds `i32::MAX`.
pub fn build_patch_sized(
    side: usize,
    reversed: bool,
) -> Result<(DeformableWorld, FixedLevel), DeformableError> {
    let mut world = DeformableWorld::new();
    let ds = N::ONE / n(4);
    let mass = N::ONE / n(16);
    let radius = N::ONE / n(32);
    let y0 = n(4);
    let half_z = n(i32::try_from(side - 1).expect("side fits i32")) * ds / n(2);

    let pid = |ix: usize, iz: usize| -> ParticleId {
        ParticleId(u64::try_from(iz * side + ix + 1).expect("pid fits u64"))
    };

    let mut p_coords: Vec<(usize, usize)> = Vec::with_capacity(side * side);
    for iz in 0..side {
        for ix in 0..side {
            p_coords.push((ix, iz));
        }
    }
    if reversed {
        p_coords.reverse();
    }
    for (ix, iz) in p_coords {
        let x = n(i32::try_from(ix).expect("ix fits i32")) * ds;
        let z = n(i32::try_from(iz).expect("iz fits i32")) * ds - half_z;
        world.add_particle(pid(ix, iz), V::new(x, y0, z), V::ZERO, mass, radius)?;
    }

    let dist_compliance = N::literal(1e-4);
    let bend_compliance = N::literal(1e-4);
    let diag = ds * n(2).sqrt();

    let mut pins: Vec<(u64, ParticleId, V)> = Vec::new();
    let mut dists: Vec<(u64, [ParticleId; 2], N)> = Vec::new();
    let mut bends: Vec<(u64, [ParticleId; 4])> = Vec::new();
    let mut next_id = 1_u64;

    // Pin edge ix == 0.
    for iz in 0..side {
        let z = n(i32::try_from(iz).expect("iz fits i32")) * ds - half_z;
        pins.push((next_id, pid(0, iz), V::new(N::ZERO, y0, z)));
        next_id += 1;
    }

    // Horizontal edges.
    for iz in 0..side {
        for ix in 0..(side - 1) {
            dists.push((next_id, [pid(ix, iz), pid(ix + 1, iz)], ds));
            next_id += 1;
        }
    }
    // Vertical (z) edges.
    for iz in 0..(side - 1) {
        for ix in 0..side {
            dists.push((next_id, [pid(ix, iz), pid(ix, iz + 1)], ds));
            next_id += 1;
        }
    }
    // Diagonal edges of each quad: (ix, iz) -> (ix + 1, iz + 1).
    for iz in 0..(side - 1) {
        for ix in 0..(side - 1) {
            dists.push((next_id, [pid(ix, iz), pid(ix + 1, iz + 1)], diag));
            next_id += 1;
        }
    }

    // Dihedral bends across every interior shared edge with consistent +y normals:
    // Quad (ix, iz) has triangles:
    //   T_a = (p00, p01, p11)  normal = (p01-p00)x(p11-p00) = +y
    //   T_b = (p00, p11, p10)  normal = (p11-p00)x(p10-p00) = +y
    // 1. Diagonal inside quad: shared edge (p00, p11), opposite corners p01 and p10.
    //    Check DihedralBend: n1 = (p1-p0)x(p2-p0) = (p11-p00)x(p10-p00) = +y
    //                        n2 = (p3-p0)x(p1-p0) = (p01-p00)x(p11-p00) = +y.
    for iz in 0..(side - 1) {
        for ix in 0..(side - 1) {
            bends.push((
                next_id,
                [
                    pid(ix, iz),
                    pid(ix + 1, iz + 1),
                    pid(ix + 1, iz),
                    pid(ix, iz + 1),
                ],
            ));
            next_id += 1;
        }
    }
    // 2. Shared vertical (z) edge between quad (ix-1, iz) and quad (ix, iz):
    //    Edge (p(ix, iz), p(ix, iz+1)).
    //    Left tri:  (p(ix,iz), p(ix,iz+1), p(ix-1,iz)) -> n1 = (0,0,1)x(-1,0,0) = -y? Wait:
    //    (0,0,1) x (-1,0,0) = (0, -1, 0) = -y!
    //    So swap edge order to (p(ix, iz+1), p(ix, iz)):
    //    e1 = (0,0,-1), e2 = p(ix-1,iz)-p(ix,iz+1) = (-1,0,-1) -> e1 x e2 = (0, +1, 0) = +y!
    //    e3 = p(ix+1,iz+1)-p(ix,iz+1) = (+1,0,0) -> e3 x e1 = (+1,0,0)x(0,0,-1) = (0, +1, 0) = +y!
    for iz in 0..(side - 1) {
        for ix in 1..(side - 1) {
            bends.push((
                next_id,
                [
                    pid(ix, iz + 1),
                    pid(ix, iz),
                    pid(ix - 1, iz),
                    pid(ix + 1, iz + 1),
                ],
            ));
            next_id += 1;
        }
    }
    // 3. Shared horizontal (x) edge between quad (ix, iz-1) and quad (ix, iz):
    //    Edge (p(ix, iz), p(ix+1, iz)): e1 = (+1,0,0).
    //    Back tri in quad (ix, iz-1): third corner p(ix, iz-1), e2 = (0,0,-1) -> e1 x e2 = (0,+1,0) = +y!
    //    Front tri in quad (ix, iz): third corner p(ix+1, iz+1), e3 = (+1,0,+1) -> e3 x e1 = (0,+1,0) = +y!
    for iz in 1..(side - 1) {
        for ix in 0..(side - 1) {
            bends.push((
                next_id,
                [
                    pid(ix, iz),
                    pid(ix + 1, iz),
                    pid(ix, iz - 1),
                    pid(ix + 1, iz + 1),
                ],
            ));
            next_id += 1;
        }
    }

    if reversed {
        bends.reverse();
        dists.reverse();
        pins.reverse();
        for (cid, ps) in bends {
            world.add_dihedral_bend(ConstraintId(cid), ps, N::ZERO, bend_compliance)?;
        }
        for (cid, ps, rest) in dists {
            world.add_distance(ConstraintId(cid), ps, rest, dist_compliance)?;
        }
        for (cid, p, target) in pins {
            world.add_pin(ConstraintId(cid), p, target, N::ZERO)?;
        }
    } else {
        for (cid, p, target) in pins {
            world.add_pin(ConstraintId(cid), p, target, N::ZERO)?;
        }
        for (cid, ps, rest) in dists {
            world.add_distance(ConstraintId(cid), ps, rest, dist_compliance)?;
        }
        for (cid, ps) in bends {
            world.add_dihedral_bend(ConstraintId(cid), ps, N::ZERO, bend_compliance)?;
        }
    }

    let level = build_patch_level()?;
    Ok((world, level))
}

/// Build the fixed-collision obstacles for the hanging patch:
/// piece 0 is a triangulated sphere, piece 1 is a solid box whose edge deflects the patch.
fn build_patch_level() -> Result<FixedLevel, DeformableError> {
    let mut builder = PieceBuilder::default();
    let sphere_source = build_triangulated_sphere(N::literal(0.7))?;
    let sphere = builder.mesh(
        0,
        &sphere_source,
        MeshPlacement {
            origin: V::new(N::literal(1.7), N::literal(2.7), N::literal(-0.7)),
            axes: V::AXES,
        },
    )?;
    let box_piece = builder.solid_box(
        0,
        V::new(N::literal(2.5), N::literal(1.9), N::literal(0.9)),
        [
            V::new(N::literal(0.7), N::ZERO, N::ZERO),
            V::new(N::ZERO, N::literal(0.9), N::ZERO),
            V::new(N::ZERO, N::ZERO, N::literal(0.7)),
        ],
    )?;
    Ok(FixedLevel::assemble(&[sphere, box_piece]))
}

/// Build a closed triangulated sphere mesh by subdividing an octahedron once (32 triangles).
fn build_triangulated_sphere(radius: N) -> Result<MeshSource, DeformableError> {
    let mut verts = vec![
        V::new(N::ONE, N::ZERO, N::ZERO),
        V::new(-N::ONE, N::ZERO, N::ZERO),
        V::new(N::ZERO, N::ONE, N::ZERO),
        V::new(N::ZERO, -N::ONE, N::ZERO),
        V::new(N::ZERO, N::ZERO, N::ONE),
        V::new(N::ZERO, N::ZERO, -N::ONE),
    ];
    let base_tris: [[usize; 3]; 8] = [
        [0, 2, 4],
        [4, 2, 1],
        [1, 2, 5],
        [5, 2, 0],
        [4, 3, 0],
        [1, 3, 4],
        [5, 3, 1],
        [0, 3, 5],
    ];
    let mut tris: Vec<[u32; 3]> = Vec::with_capacity(32);
    for [a, b, c] in base_tris {
        let ab = add_midpoint(&mut verts, a, b);
        let bc = add_midpoint(&mut verts, b, c);
        let ca = add_midpoint(&mut verts, c, a);
        let a32 = u32::try_from(a).expect("vertex fits u32");
        let b32 = u32::try_from(b).expect("vertex fits u32");
        let c32 = u32::try_from(c).expect("vertex fits u32");
        tris.push([a32, ab, ca]);
        tris.push([b32, bc, ab]);
        tris.push([c32, ca, bc]);
        tris.push([ab, bc, ca]);
    }
    let scaled: Vec<V> = verts.into_iter().map(|v| v * radius).collect();
    Ok(MeshSource::new(scaled, tris)?)
}

fn add_midpoint(verts: &mut Vec<V>, a: usize, b: usize) -> u32 {
    let mid = verts[a] + verts[b];
    let len = mid.length();
    let unit = mid / len;
    let idx = verts.len();
    verts.push(unit);
    u32::try_from(idx).expect("vertex fits u32")
}

/// Build the 4x4x4 cell tetrahedral block fixture (125 particles, 320 tetrahedra).
///
/// # Errors
/// Propagates any construction validation error.
pub fn build_block(reversed: bool) -> Result<DeformableWorld, DeformableError> {
    build_block_sized(BLOCK_CELLS, reversed)
}

/// Build an `nx` by `nx` by `nx` cell tetrahedral block (for fixtures and cost runs).
///
/// # Errors
/// Propagates any construction validation error.
///
/// # Panics
/// Panics if `cells` exceeds `i32::MAX`.
pub fn build_block_sized(cells: usize, reversed: bool) -> Result<DeformableWorld, DeformableError> {
    let mut world = DeformableWorld::new();
    let side = cells + 1;
    let ds = N::ONE / n(i32::try_from(cells).expect("cells fit i32"));
    let half = N::ONE / n(2);
    let mass = N::ONE / n(8);
    let radius = ds / n(16);

    let pid = |ix: usize, iy: usize, iz: usize| -> ParticleId {
        ParticleId(u64::try_from((iy * side + iz) * side + ix + 1).expect("pid fits u64"))
    };

    let mut coords: Vec<(usize, usize, usize)> = Vec::with_capacity(side * side * side);
    for iy in 0..side {
        for iz in 0..side {
            for ix in 0..side {
                coords.push((ix, iy, iz));
            }
        }
    }
    if reversed {
        coords.reverse();
    }
    for (ix, iy, iz) in coords {
        let x = n(i32::try_from(ix).expect("ix fits i32")) * ds - half;
        let y = n(i32::try_from(iy).expect("iy fits i32")) * ds;
        let z = n(i32::try_from(iz).expect("iz fits i32")) * ds - half;
        world.add_particle(pid(ix, iy, iz), V::new(x, y, z), V::ZERO, mass, radius)?;
    }

    let dist_compliance = N::literal(2e-4);
    let vol_compliance = N::literal(1e-8);

    let mut edge_pairs: Vec<(ParticleId, ParticleId)> = Vec::new();
    let mut tets: Vec<[ParticleId; 4]> = Vec::with_capacity(cells * cells * cells * 5);

    for iy in 0..cells {
        for iz in 0..cells {
            for ix in 0..cells {
                let c000 = pid(ix, iy, iz);
                let c100 = pid(ix + 1, iy, iz);
                let c010 = pid(ix, iy + 1, iz);
                let c110 = pid(ix + 1, iy + 1, iz);
                let c001 = pid(ix, iy, iz + 1);
                let c101 = pid(ix + 1, iy, iz + 1);
                let c011 = pid(ix, iy + 1, iz + 1);
                let c111 = pid(ix + 1, iy + 1, iz + 1);

                let cell_tets = if (ix + iy + iz).is_multiple_of(2) {
                    [
                        [c000, c110, c011, c101],
                        [c100, c000, c110, c101],
                        [c010, c110, c000, c011],
                        [c001, c000, c101, c011],
                        [c111, c101, c110, c011],
                    ]
                } else {
                    [
                        [c100, c010, c001, c111],
                        [c000, c100, c010, c001],
                        [c110, c010, c100, c111],
                        [c101, c100, c001, c111],
                        [c011, c001, c010, c111],
                    ]
                };

                for tet in cell_tets {
                    tets.push(tet);
                    let pairs = [
                        (tet[0], tet[1]),
                        (tet[0], tet[2]),
                        (tet[0], tet[3]),
                        (tet[1], tet[2]),
                        (tet[1], tet[3]),
                        (tet[2], tet[3]),
                    ];
                    for (a, b) in pairs {
                        let ordered = if a < b { (a, b) } else { (b, a) };
                        edge_pairs.push(ordered);
                    }
                }
            }
        }
    }

    edge_pairs.sort_unstable();
    edge_pairs.dedup();

    let mut dists: Vec<(u64, [ParticleId; 2], N)> = Vec::with_capacity(edge_pairs.len());
    let mut vols: Vec<(u64, [ParticleId; 4], N)> = Vec::with_capacity(tets.len());
    let mut next_id = 1_u64;

    for (a, b) in edge_pairs {
        let pa = world.particle(a).expect("edge particle a").position;
        let pb = world.particle(b).expect("edge particle b").position;
        dists.push((next_id, [a, b], (pb - pa).length()));
        next_id += 1;
    }
    for tet in tets {
        let p0 = world.particle(tet[0]).expect("tet p0").position;
        let p1 = world.particle(tet[1]).expect("tet p1").position;
        let p2 = world.particle(tet[2]).expect("tet p2").position;
        let p3 = world.particle(tet[3]).expect("tet p3").position;
        let vol = (p1 - p0).cross(p2 - p0).dot(p3 - p0) / n(6);
        let (ordered_tet, pos_vol) = if vol < N::ZERO {
            ([tet[0], tet[2], tet[1], tet[3]], -vol)
        } else {
            (tet, vol)
        };
        vols.push((next_id, ordered_tet, pos_vol));
        next_id += 1;
    }

    if reversed {
        vols.reverse();
        dists.reverse();
        for (cid, tet, vol) in vols {
            world.add_volume(ConstraintId(cid), tet, vol, vol_compliance)?;
        }
        for (cid, ps, rest) in dists {
            world.add_distance(ConstraintId(cid), ps, rest, dist_compliance)?;
        }
    } else {
        for (cid, ps, rest) in dists {
            world.add_distance(ConstraintId(cid), ps, rest, dist_compliance)?;
        }
        for (cid, tet, vol) in vols {
            world.add_volume(ConstraintId(cid), tet, vol, vol_compliance)?;
        }
    }

    Ok(world)
}

/// Build the fixed-collision press boxes for the squeezed block at a given tick `1..=600`.
///
/// For ticks `1..=60`, both boxes move inward symmetrically by `0.075` each (total 15% + radius squeeze).
/// For ticks `61..=120`, both boxes hold at maximum compression.
/// From tick `121` onward, both boxes move clear so the block springs back freely.
///
/// # Panics
/// Panics if `tick` exceeds `i32::MAX` or the press box geometry is invalid.
#[must_use]
pub fn block_level_for_tick(tick: u32) -> FixedLevel {
    let mut builder = PieceBuilder::default();
    let half_h = N::ONE / n(2);
    let half_xz = n(2);
    let max_indent = N::literal(0.075);

    let (bottom_top, top_bottom) = if tick == 0 {
        (N::ZERO, N::ONE)
    } else if tick <= 60 {
        let frac = n(i32::try_from(tick).expect("tick fits i32")) / n(60);
        let indent = max_indent * frac;
        (indent, N::ONE - indent)
    } else if tick <= BLOCK_PRESS_TICKS {
        (max_indent, N::ONE - max_indent)
    } else {
        (n(-2), n(3))
    };

    let bottom = builder
        .solid_box(
            0,
            V::new(N::ZERO, bottom_top - half_h, N::ZERO),
            [
                V::new(half_xz, N::ZERO, N::ZERO),
                V::new(N::ZERO, half_h, N::ZERO),
                V::new(N::ZERO, N::ZERO, half_xz),
            ],
        )
        .expect("valid bottom press box");
    let top = builder
        .solid_box(
            0,
            V::new(N::ZERO, top_bottom + half_h, N::ZERO),
            [
                V::new(half_xz, N::ZERO, N::ZERO),
                V::new(N::ZERO, half_h, N::ZERO),
                V::new(N::ZERO, N::ZERO, half_xz),
            ],
        )
        .expect("valid top press box");
    FixedLevel::assemble(&[bottom, top])
}

/// Mean distance between corresponding particles on the bottom (`iy == 0`) and top (`iy == cells`) faces.
///
/// # Panics
/// Panics if expected face particle identities are missing from `world`.
pub fn block_thickness(world: &DeformableWorld, cells: usize) -> N {
    let side = cells + 1;
    let mut sum = N::ZERO;
    let mut count = 0_i32;
    for iz in 0..side {
        for ix in 0..side {
            let bottom_id = ParticleId(u64::try_from(iz * side + ix + 1).expect("pid fits u64"));
            let top_id = ParticleId(
                u64::try_from((cells * side + iz) * side + ix + 1).expect("pid fits u64"),
            );
            let p_bot = world.particle(bottom_id).expect("bottom particle").position;
            let p_top = world.particle(top_id).expect("top particle").position;
            sum = sum + (p_top - p_bot).length();
            count += 1;
        }
    }
    sum / n(count)
}

/// Sum of signed volumes of all volume constraints in `world`.
///
/// # Panics
/// Panics if any volume constraint references a missing particle.
pub fn total_volume(world: &DeformableWorld) -> N {
    let mut sum = N::ZERO;
    for constraint in world.constraints() {
        if let crate::ConstraintKind::Volume { particles, .. } = constraint.kind {
            let p0 = world.particle(particles[0]).expect("p0").position;
            let p1 = world.particle(particles[1]).expect("p1").position;
            let p2 = world.particle(particles[2]).expect("p2").position;
            let p3 = world.particle(particles[3]).expect("p3").position;
            sum = sum + (p1 - p0).cross(p2 - p0).dot(p3 - p0) / n(6);
        }
    }
    sum
}
