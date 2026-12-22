use std::num::NonZeroUsize;

use thrum_core::{
    WorldEpoch,
    profile::{Number as N, StateEncode},
    sim::{RuleSetIdentity, RuntimeHistory},
};
use thrum_deformables::{
    ConstraintId, ConstraintKind, DEFAULT_SUBSTEPS, DeformableError, DeformableGame,
    DeformableWorld, FixtureTick, ParticleId, StepConfig,
    fixtures::{
        BLOCK_CELLS, BLOCK_PRESS_TICKS, FIXTURE_TICKS, PATCH_SIDE, STRAND_PARTICLES, block_config,
        block_level_for_tick, block_thickness, build_block, build_patch, build_strand,
        patch_config, strand_config, total_volume,
    },
};
use thrum_sim3d::{
    CONTACT_TOLERANCE_DENOMINATOR, FixedLevel, FixedPrimitive, Heightfield, MeshPlacement,
    MeshSource, PieceBuilder, Vector3 as V,
};

const SUBSTEPS: [u32; 5] = [1, 2, 4, 8, 16];

fn n(value: i32) -> N {
    N::from_i32(value)
}

fn contact_tolerance() -> N {
    N::ONE / n(CONTACT_TOLERANCE_DENOMINATOR)
}

/// Cosine of 10 degrees (~0.98480775). A turn >= 10° has `cos <= COS_10_DEG`.
fn cos_10_deg() -> N {
    N::literal(0.984_807_7)
}

/// Cosine of 120 degrees (-0.5). A bend <= 90° + 30° = 120° has `cos >= -0.5`.
fn cos_120_deg() -> N {
    -N::ONE / n(2)
}

fn strand_total_length(world: &DeformableWorld) -> N {
    let mut len = N::ZERO;
    for i in 1..u64::try_from(STRAND_PARTICLES).expect("fits u64") {
        let a = world.particle(ParticleId(i)).expect("a").position;
        let b = world.particle(ParticleId(i + 1)).expect("b").position;
        len = len + (b - a).length();
    }
    len
}

#[test]
fn strand_substep_sweep_and_default() {
    let ds = N::ONE / n(4);
    let rest_length = n(i32::try_from(STRAND_PARTICLES - 1).expect("fits i32")) * ds;
    let pin_y = n(16);
    let radius = N::ONE / n(32);
    let pen_limit = radius + contact_tolerance();

    for substeps in SUBSTEPS {
        let (mut world, level) = build_strand(false).expect("build strand");
        let cfg = strand_config(substeps);

        let mut min_free_y = pin_y;
        let mut min_free_x = rest_length;
        let mut min_bend_cos = N::ONE;
        let mut total_shortening = 0_usize;
        let mut peak_stretch = N::ZERO;
        let mut peak_pen = N::ZERO;

        for _ in 0..FIXTURE_TICKS {
            let m = world.step(cfg, Some(&level)).expect("step strand");
            let free = world
                .particle(ParticleId(
                    u64::try_from(STRAND_PARTICLES).expect("fits u64"),
                ))
                .expect("free end")
                .position;
            let pin = world.particle(ParticleId(1)).expect("pin").position;
            assert_eq!(pin, V::new(N::ZERO, pin_y, N::ZERO), "pin must not drift");
            if free.y < min_free_y {
                min_free_y = free.y;
            }
            if free.x < min_free_x {
                min_free_x = free.x;
            }
            if m.min_bend_cos < min_bend_cos {
                min_bend_cos = m.min_bend_cos;
            }
            total_shortening += m.shortening_corrections;
            if m.max_stretch_error > peak_stretch {
                peak_stretch = m.max_stretch_error;
            }
            if m.max_penetration > peak_pen {
                peak_pen = m.max_penetration;
            }
        }

        let drop = pin_y - min_free_y;
        assert!(
            drop >= rest_length / n(2),
            "substeps={substeps}: free end drop {drop:?} < half rest length"
        );
        assert!(
            min_free_x < N::ZERO,
            "substeps={substeps}: free end did not swing past pin plane (min_x={min_free_x:?})"
        );
        assert!(
            min_bend_cos <= cos_10_deg(),
            "substeps={substeps}: strand did not bend by 10 deg (min_cos={min_bend_cos:?})"
        );
        assert!(
            total_shortening > 0,
            "substeps={substeps}: no stretched segment received a shortening correction"
        );
        assert!(
            peak_stretch <= N::ONE / n(2),
            "substeps={substeps}: peak stretch {peak_stretch:?} > 0.50"
        );
        assert!(
            min_bend_cos >= cos_120_deg(),
            "substeps={substeps}: bend exceeded 120 deg (min_cos={min_bend_cos:?})"
        );
        assert!(
            peak_pen <= pen_limit,
            "substeps={substeps}: penetration {peak_pen:?} > {pen_limit:?}"
        );

        let end_len = strand_total_length(&world);
        let len_err = (end_len - rest_length).abs() / rest_length;
        if substeps == DEFAULT_SUBSTEPS {
            assert!(
                len_err <= N::ONE / n(20),
                "default substeps={substeps}: final strand length error {len_err:?} > 5%"
            );
        }
        println!(
            "TABLE strand substeps={substeps} peak_stretch={peak_stretch:?} min_bend_cos={min_bend_cos:?} peak_pen={peak_pen:?} end_len_err={len_err:?}"
        );
    }
}

/// Extract outward-oriented face planes `(unit_normal, offset)` for the convex triangulated
/// sphere (piece 0 of the patch level), centered at `sphere_center`.
fn sphere_polyhedron_planes(level: &FixedLevel, sphere_center: V) -> Vec<(V, N)> {
    let mut planes = Vec::new();
    let big = V::new(n(100), n(100), n(100));
    level.visit_primitives(-big, big, 1, |id, prim| {
        if id.piece == 0
            && let FixedPrimitive::Triangle([a, b, c]) = prim
        {
            let raw = (b - a).cross(c - a);
            let len = raw.length();
            if len > N::ZERO {
                let mut normal = raw / len;
                if normal.dot(a - sphere_center) < N::ZERO {
                    normal = -normal;
                }
                planes.push((normal, normal.dot(a)));
            }
        }
    });
    assert_eq!(planes.len(), 32, "triangulated sphere must have 32 faces");
    planes
}

/// True sphere-vs-convex-polyhedron penetration depth `max(0, radius - max_f(dot(n_f, p) - d_f))`.
/// Unlike zero-thickness triangle `depth()`, this grows unboundedly if a particle tunnels inside.
fn max_polyhedron_penetration(
    world: &DeformableWorld,
    planes: &[(V, N)],
    sphere_center: V,
    sphere_radius: N,
) -> N {
    let mut worst = N::ZERO;
    for particle in world.particles() {
        let bound = sphere_radius + particle.radius;
        let offset = particle.position - sphere_center;
        if offset.dot(offset) >= bound * bound {
            continue;
        }
        let mut signed_outside = n(-1_000_000);
        for &(normal, plane_offset) in planes {
            let s = normal.dot(particle.position) - plane_offset;
            if s > signed_outside {
                signed_outside = s;
            }
        }
        let pen = (particle.radius - signed_outside).max(N::ZERO);
        if pen > worst {
            worst = pen;
        }
    }
    worst
}

fn run_patch_substeps(substeps_list: &[u32]) {
    let ds = N::ONE / n(4);
    let y0 = n(4);
    let radius = N::ONE / n(32);
    let pen_limit = radius + contact_tolerance();
    let sphere_center = V::new(N::literal(1.7), N::literal(2.7), N::literal(-0.7));

    for &substeps in substeps_list {
        let (mut world, level) = build_patch(false).expect("build patch");
        let sphere_planes = sphere_polyhedron_planes(&level, sphere_center);
        let cfg = patch_config(substeps);

        let mut min_free_edge_y = y0;
        let mut min_supported_bend_cos = N::ONE;
        let mut min_bend_cos = N::ONE;
        let mut peak_stretch = N::ZERO;
        let mut peak_pen = N::ZERO;
        let mut peak_sphere_pen = N::ZERO;
        let mut contacted_pieces = 0_u64;

        for _ in 0..FIXTURE_TICKS {
            let m = world.step(cfg, Some(&level)).expect("step patch");
            contacted_pieces |= m.contacted_pieces;
            if m.contact_corrections > 0 && m.min_bend_cos < min_supported_bend_cos {
                min_supported_bend_cos = m.min_bend_cos;
            }
            if m.min_bend_cos < min_bend_cos {
                min_bend_cos = m.min_bend_cos;
            }
            if m.max_stretch_error > peak_stretch {
                peak_stretch = m.max_stretch_error;
            }
            if m.max_penetration > peak_pen {
                peak_pen = m.max_penetration;
            }
            let sphere_pen =
                max_polyhedron_penetration(&world, &sphere_planes, sphere_center, N::literal(0.7));
            if sphere_pen > peak_sphere_pen {
                peak_sphere_pen = sphere_pen;
            }
            for iz in 0..PATCH_SIDE {
                let free_id = ParticleId(
                    u64::try_from(iz * PATCH_SIDE + (PATCH_SIDE - 1) + 1).expect("fits u64"),
                );
                let py = world.particle(free_id).expect("free edge").position.y;
                if py < min_free_edge_y {
                    min_free_edge_y = py;
                }
            }
        }

        let drop = y0 - min_free_edge_y;
        assert!(
            drop >= ds,
            "substeps={substeps}: patch free edge drop {drop:?} < grid spacing {ds:?}"
        );
        assert_eq!(
            contacted_pieces & 0b11,
            0b11,
            "substeps={substeps}: both sphere (bit 0) and box (bit 1) must cause contacts, got {contacted_pieces:#b}"
        );
        assert!(
            min_supported_bend_cos <= cos_10_deg(),
            "substeps={substeps}: patch did not bend >= 10 deg during support (min_cos={min_supported_bend_cos:?})"
        );
        assert!(
            peak_stretch <= N::ONE / n(2),
            "substeps={substeps}: peak stretch {peak_stretch:?} > 0.50"
        );
        assert!(
            min_bend_cos >= cos_120_deg(),
            "substeps={substeps}: patch bend exceeded 120 deg (min_cos={min_bend_cos:?})"
        );
        assert!(
            peak_pen <= pen_limit,
            "substeps={substeps}: penetration {peak_pen:?} > {pen_limit:?}"
        );
        assert!(
            peak_sphere_pen <= pen_limit,
            "substeps={substeps}: closed-sphere penetration {peak_sphere_pen:?} > {pen_limit:?}"
        );

        // Check final edge lengths at tick 600.
        let mut end_max_ratio = N::ZERO;
        for c in world.constraints() {
            if let ConstraintKind::Distance {
                particles,
                rest_length,
                ..
            } = c.kind
            {
                let a = world.particle(particles[0]).expect("a").position;
                let b = world.particle(particles[1]).expect("b").position;
                let ratio = (b - a).length() / rest_length;
                if ratio > end_max_ratio {
                    end_max_ratio = ratio;
                }
            }
        }
        if substeps == DEFAULT_SUBSTEPS {
            assert!(
                end_max_ratio <= n(11) / n(10),
                "default substeps={substeps}: patch edge ratio {end_max_ratio:?} > 1.10"
            );
        }
    }
}

#[test]
fn patch_substeps_1_to_4() {
    run_patch_substeps(&[1, 2, 4]);
}

#[test]
fn patch_substep_8() {
    run_patch_substeps(&[8]);
}

#[test]
fn patch_substep_16() {
    run_patch_substeps(&[16]);
}

fn run_block_substeps(substeps_list: &[u32]) {
    let ds = N::ONE / n(i32::try_from(BLOCK_CELLS).expect("fits i32"));
    let radius = ds / n(16);
    let pen_limit = radius + contact_tolerance();
    let rest_thickness = N::ONE;
    let rest_volume = N::ONE;

    for &substeps in substeps_list {
        let mut world = build_block(false).expect("build block");
        let cfg = block_config(substeps);

        let mut peak_stretch = N::ZERO;
        let mut peak_vol_err = N::ZERO;
        let mut peak_pen = N::ZERO;
        let mut contacted_pieces = 0_u64;
        let mut thickness_120 = N::ZERO;

        for tick in 1..=FIXTURE_TICKS {
            let level = block_level_for_tick(tick);
            let m = world.step(cfg, Some(&level)).expect("step block");
            contacted_pieces |= m.contacted_pieces;
            if m.max_stretch_error > peak_stretch {
                peak_stretch = m.max_stretch_error;
            }
            if m.max_volume_error > peak_vol_err {
                peak_vol_err = m.max_volume_error;
            }
            if m.max_penetration > peak_pen {
                peak_pen = m.max_penetration;
            }
            if tick == BLOCK_PRESS_TICKS {
                thickness_120 = block_thickness(&world, BLOCK_CELLS);
                // Loaded top/bottom face corners must slide freely along the press boxes rather
                // than being welded to their initial x = 0.50 coordinate.
                let corner_x = world
                    .particle(ParticleId(5))
                    .expect("bottom corner")
                    .position
                    .x;
                assert!(
                    (corner_x - N::ONE / n(2)).abs() > N::ZERO,
                    "substeps={substeps}: loaded block face corner stayed welded at x={corner_x:?}"
                );
                if substeps == DEFAULT_SUBSTEPS {
                    assert!(
                        corner_x > N::ONE / n(2),
                        "default substeps={substeps}: expected outward lateral expansion, got x={corner_x:?}"
                    );
                }
            }
        }

        let thickness_600 = block_thickness(&world, BLOCK_CELLS);
        let volume_600 = total_volume(&world);

        assert_eq!(
            contacted_pieces & 0b11,
            0b11,
            "substeps={substeps}: both press boxes must contact block, got {contacted_pieces:#b}"
        );
        assert!(
            thickness_120 <= rest_thickness * n(9) / n(10),
            "substeps={substeps}: thickness at tick 120 ({thickness_120:?}) not >= 10% below rest"
        );
        assert!(
            (thickness_600 - rest_thickness).abs() <= rest_thickness / n(20),
            "substeps={substeps}: thickness at tick 600 ({thickness_600:?}) not within 5% of rest"
        );
        assert!(
            peak_stretch <= N::ONE / n(2),
            "substeps={substeps}: peak stretch {peak_stretch:?} > 0.50"
        );
        assert!(
            peak_vol_err <= N::ONE / n(2),
            "substeps={substeps}: peak volume error {peak_vol_err:?} > 0.50"
        );
        assert!(
            peak_pen <= pen_limit,
            "substeps={substeps}: penetration {peak_pen:?} > {pen_limit:?}"
        );
        let vol_err_600 = (volume_600 - rest_volume).abs() / rest_volume;
        if substeps == DEFAULT_SUBSTEPS {
            assert!(
                vol_err_600 <= N::ONE / n(10),
                "default substeps={substeps}: total volume error {vol_err_600:?} > 10%"
            );
        }
    }
}

#[test]
fn block_substeps_1_to_8() {
    run_block_substeps(&[1, 2, 4, 8]);
}

#[test]
fn block_substep_16() {
    run_block_substeps(&[16]);
}

fn check_replay_and_order(
    name: &str,
    forward_world: &DeformableWorld,
    reversed_world: DeformableWorld,
    config: StepConfig,
    static_level: Option<FixedLevel>,
    stage_builder: Option<fn(u32) -> FixedLevel>,
) {
    let dt = config.dt;
    let window = NonZeroUsize::new(8).expect("nonzero window");
    let rule_id = RuleSetIdentity([7_u8; 32]);

    // 1. Straight run for 80 ticks (with a zero-duration check at tick 30).
    let (mut rt_straight, mut game_straight, mut cand_straight) = DeformableGame::new_runtime(
        WorldEpoch(1),
        forward_world.clone(),
        config,
        static_level
            .as_ref()
            .map(|l| FixedLevel::assemble(l.pieces())),
        stage_builder,
    )
    .expect("straight runtime");
    rt_straight.publish_initial(&mut game_straight, &mut cand_straight);

    let mut straight_digests = Vec::with_capacity(80);
    let mut baseline_bytes = Vec::new();
    let baseline_tick = 40_u32;

    for tick in 1..=80_u32 {
        game_straight.current_tick = FixtureTick {
            dt,
            level_stage: tick,
        };
        game_straight.sync_level(tick);
        rt_straight
            .step(&mut game_straight, &mut cand_straight)
            .expect("straight step");
        let digest = rt_straight
            .world_digest(&game_straight.world, |_, _| {})
            .expect("digest");
        straight_digests.push(digest);

        if tick == 30 {
            // Verify zero-duration tick preserves state digest identically.
            let mut zero_world = game_straight.world.clone();
            let mut zero_cfg = config;
            zero_cfg.dt = N::ZERO;
            zero_world
                .step(zero_cfg, game_straight.level.as_ref())
                .expect("zero-duration step");
            assert_eq!(
                zero_world, game_straight.world,
                "{name}: zero-duration tick changed world state"
            );
            let zero_digest = rt_straight
                .world_digest(&zero_world, |_, _| {})
                .expect("zero digest");
            assert_eq!(
                zero_digest, digest,
                "{name}: zero-duration tick changed world digest"
            );
        }

        if tick == baseline_tick {
            rt_straight
                .write_world_image(rule_id, &game_straight.world, &mut baseline_bytes)
                .expect("write baseline");
        }
    }

    // 2. Eight-tick rewind during motion (at tick 60, rewind 8 ticks to 52, replay to 80).
    let (mut rt_rewind, mut game_rewind, mut cand_rewind) = DeformableGame::new_runtime(
        WorldEpoch(2),
        forward_world.clone(),
        config,
        static_level
            .as_ref()
            .map(|l| FixedLevel::assemble(l.pieces())),
        stage_builder,
    )
    .expect("rewind runtime");
    rt_rewind.publish_initial(&mut game_rewind, &mut cand_rewind);
    let mut history = RuntimeHistory::new(&rt_rewind, &game_rewind, window);

    for tick in 1..=60_u32 {
        let req = FixtureTick {
            dt,
            level_stage: tick,
        };
        history
            .step(&mut rt_rewind, &mut game_rewind, &mut cand_rewind, &req)
            .expect("history step");
    }
    history
        .rewind(&mut rt_rewind, &mut game_rewind, 8)
        .expect("8-tick rewind");
    while history
        .replay_next(&mut rt_rewind, &mut game_rewind, &mut cand_rewind)
        .expect("replay next")
    {
        let t = usize::try_from(rt_rewind.tick()).expect("tick fits usize");
        let d = rt_rewind
            .world_digest(&game_rewind.world, |_, _| {})
            .expect("rewind digest");
        assert_eq!(
            d,
            straight_digests[t - 1],
            "{name}: rewind replay digest mismatch at tick {t}"
        );
    }
    for tick in 61..=80_u32 {
        let req = FixtureTick {
            dt,
            level_stage: tick,
        };
        history
            .step(&mut rt_rewind, &mut game_rewind, &mut cand_rewind, &req)
            .expect("post-rewind step");
        let d = rt_rewind
            .world_digest(&game_rewind.world, |_, _| {})
            .expect("post-rewind digest");
        assert_eq!(
            d,
            straight_digests[usize::try_from(tick).expect("fits") - 1],
            "{name}: post-rewind digest mismatch at tick {tick}"
        );
    }

    // 3. Baseline restore at tick 40 and step through tick 80.
    let (mut rt_base, mut game_base, mut cand_base) = DeformableGame::new_runtime(
        WorldEpoch(3),
        DeformableWorld::new(),
        config,
        static_level
            .as_ref()
            .map(|l| FixedLevel::assemble(l.pieces())),
        stage_builder,
    )
    .expect("baseline runtime");
    rt_base
        .restore_world_image(
            rule_id,
            &mut game_base.world,
            &baseline_bytes,
            16 * 1024 * 1024,
        )
        .expect("restore baseline");
    rt_base.publish_initial(&mut game_base, &mut cand_base);
    let restored_digest = rt_base
        .world_digest(&game_base.world, |_, _| {})
        .expect("restored digest");
    assert_eq!(
        restored_digest,
        straight_digests[usize::try_from(baseline_tick).expect("fits") - 1],
        "{name}: baseline restore digest mismatch at tick {baseline_tick}"
    );
    for tick in (baseline_tick + 1)..=80_u32 {
        game_base.current_tick = FixtureTick {
            dt,
            level_stage: tick,
        };
        game_base.sync_level(tick);
        rt_base
            .step(&mut game_base, &mut cand_base)
            .expect("post-baseline step");
        let d = rt_base
            .world_digest(&game_base.world, |_, _| {})
            .expect("post-baseline digest");
        assert_eq!(
            d,
            straight_digests[usize::try_from(tick).expect("fits") - 1],
            "{name}: post-baseline digest mismatch at tick {tick}"
        );
    }

    // 4. Reversed construction order produces identical particle states by identity.
    let (mut rt_rev, mut game_rev, mut cand_rev) = DeformableGame::new_runtime(
        WorldEpoch(4),
        reversed_world,
        config,
        static_level,
        stage_builder,
    )
    .expect("reversed runtime");
    rt_rev.publish_initial(&mut game_rev, &mut cand_rev);
    for tick in 1..=80_u32 {
        game_rev.current_tick = FixtureTick {
            dt,
            level_stage: tick,
        };
        game_rev.sync_level(tick);
        rt_rev
            .step(&mut game_rev, &mut cand_rev)
            .expect("reversed step");
    }
    assert_eq!(
        game_rev.world.particles(),
        game_straight.world.particles(),
        "{name}: reversed construction order changed particle states"
    );
}

#[test]
fn zero_duration_rewind_baseline_and_reversed_order() {
    let (strand_fwd, strand_level) = build_strand(false).expect("strand fwd");
    let (strand_rev, _) = build_strand(true).expect("strand rev");
    check_replay_and_order(
        "strand",
        &strand_fwd,
        strand_rev,
        strand_config(DEFAULT_SUBSTEPS),
        Some(strand_level),
        None,
    );

    let (patch_fwd, patch_level) = build_patch(false).expect("patch fwd");
    let (patch_rev, _) = build_patch(true).expect("patch rev");
    check_replay_and_order(
        "patch",
        &patch_fwd,
        patch_rev,
        patch_config(DEFAULT_SUBSTEPS),
        Some(patch_level),
        None,
    );

    let block_fwd = build_block(false).expect("block fwd");
    let block_rev = build_block(true).expect("block rev");
    check_replay_and_order(
        "block",
        &block_fwd,
        block_rev,
        block_config(DEFAULT_SUBSTEPS),
        None,
        Some(block_level_for_tick),
    );
}

#[test]
fn construction_rejections_and_empty_world() {
    let mut world = DeformableWorld::new();

    // Empty world does zero work.
    let empty_metrics = world
        .step(StepConfig::default(), None)
        .expect("empty world step");
    assert_eq!(empty_metrics.particles_visited, 0);
    assert_eq!(empty_metrics.constraints_visited, 0);
    assert_eq!(empty_metrics.contacts_visited, 0);

    // Zero mass rejected and named.
    let err_zero_mass = world
        .add_particle(ParticleId(1), V::ZERO, V::ZERO, N::ZERO, N::ZERO)
        .expect_err("zero mass rejected");
    assert!(matches!(
        err_zero_mass,
        DeformableError::InvalidMass {
            particle: ParticleId(1)
        }
    ));
    assert!(err_zero_mass.to_string().contains("mass"));

    // Non-finite mass rejected and named (1 / 0 = +inf, 0 / 0 = NaN).
    let inf = N::ONE / N::ZERO;
    let nan = N::ZERO / N::ZERO;
    assert!(!inf.is_finite());
    assert!(!nan.is_finite());
    assert!(matches!(
        world.add_particle(ParticleId(2), V::ZERO, V::ZERO, inf, N::ZERO),
        Err(DeformableError::InvalidMass {
            particle: ParticleId(2)
        })
    ));
    assert!(matches!(
        world.add_particle(ParticleId(3), V::ZERO, V::ZERO, nan, N::ZERO),
        Err(DeformableError::InvalidMass {
            particle: ParticleId(3)
        })
    ));

    // Seed valid particles for constraint rejection tests.
    world
        .add_particle(ParticleId(1), V::ZERO, V::ZERO, N::ONE, N::ZERO)
        .expect("p1");
    world
        .add_particle(ParticleId(2), V::AXES[0], V::ZERO, N::ONE, N::ZERO)
        .expect("p2");
    world
        .add_particle(ParticleId(3), V::AXES[0] * n(2), V::ZERO, N::ONE, N::ZERO)
        .expect("p3 collinear");
    world
        .add_particle(ParticleId(4), V::AXES[1], V::ZERO, N::ONE, N::ZERO)
        .expect("p4");
    world
        .add_particle(ParticleId(5), V::AXES[2], V::ZERO, N::ONE, N::ZERO)
        .expect("p5");

    // Zero-length distance constraint rejected and named.
    let err_zero_len = world
        .add_distance(
            ConstraintId(10),
            [ParticleId(1), ParticleId(2)],
            N::ZERO,
            N::ZERO,
        )
        .expect_err("zero-length constraint rejected");
    assert!(matches!(
        err_zero_len,
        DeformableError::ZeroLengthConstraint {
            constraint: ConstraintId(10)
        }
    ));
    assert!(err_zero_len.to_string().contains("zero-length"));

    // Zero-area triangle rejected and named (collinear p1, p2, p3).
    let err_zero_area = world
        .validate_triangle(
            ConstraintId(20),
            [ParticleId(1), ParticleId(2), ParticleId(3)],
        )
        .expect_err("zero-area triangle rejected");
    assert!(matches!(
        err_zero_area,
        DeformableError::ZeroAreaTriangle {
            constraint: ConstraintId(20)
        }
    ));
    assert!(err_zero_area.to_string().contains("zero-area"));

    let err_bend_zero_area = world
        .add_dihedral_bend(
            ConstraintId(21),
            [ParticleId(1), ParticleId(2), ParticleId(3), ParticleId(4)],
            N::ZERO,
            N::ZERO,
        )
        .expect_err("zero-area dihedral triangle rejected");
    assert!(matches!(
        err_bend_zero_area,
        DeformableError::ZeroAreaTriangle {
            constraint: ConstraintId(21)
        }
    ));

    // Zero-volume (coplanar) and negative-volume (inverted) tetrahedra rejected and named.
    let err_zero_vol = world
        .add_volume(
            ConstraintId(30),
            [ParticleId(1), ParticleId(2), ParticleId(3), ParticleId(4)],
            N::ONE,
            N::ZERO,
        )
        .expect_err("zero-volume tet rejected");
    assert!(matches!(
        err_zero_vol,
        DeformableError::InvalidTetrahedronVolume {
            constraint: ConstraintId(30)
        }
    ));
    assert!(err_zero_vol.to_string().contains("volume"));

    // Negative volume: swap p2 and p4 on (origin, +x, +y, +z) -> (origin, +y, +x, +z) has volume -1/6.
    let err_neg_vol = world
        .add_volume(
            ConstraintId(31),
            [ParticleId(1), ParticleId(4), ParticleId(2), ParticleId(5)],
            N::ONE / n(6),
            N::ZERO,
        )
        .expect_err("negative-volume tet rejected");
    assert!(matches!(
        err_neg_vol,
        DeformableError::InvalidTetrahedronVolume {
            constraint: ConstraintId(31)
        }
    ));
}

#[test]
fn thin_surface_swept_contact_prevents_tunneling() {
    let radius = N::ONE / n(32);
    let mut builder = PieceBuilder::default();

    // 1. High-speed particle (20 m/s downward, > radius / h even at 8 sub-steps) against a thin
    //    two-sided horizontal triangle at y = 0.
    let tri_mesh = MeshSource::new(
        vec![
            V::new(n(-2), N::ZERO, n(-2)),
            V::new(n(2), N::ZERO, n(-2)),
            V::new(N::ZERO, N::ZERO, n(2)),
        ],
        vec![[0, 1, 2]],
    )
    .expect("thin triangle mesh");
    let tri_piece = builder
        .mesh(0, &tri_mesh, MeshPlacement::IDENTITY)
        .expect("tri piece");
    let tri_level = FixedLevel::assemble(&[tri_piece]);

    for substeps in [1_u32, DEFAULT_SUBSTEPS] {
        let mut world = DeformableWorld::new();
        world
            .add_particle(
                ParticleId(1),
                V::new(N::ZERO, N::ONE / n(4), N::ZERO),
                V::new(N::ZERO, n(-20), N::ZERO),
                N::ONE,
                radius,
            )
            .expect("fast particle");
        let cfg = StepConfig {
            substeps,
            ..StepConfig::default()
        };
        for _ in 0..10 {
            world.step(cfg, Some(&tri_level)).expect("step fast tri");
            let y = world.particle(ParticleId(1)).expect("p1").position.y;
            assert!(
                y >= radius - contact_tolerance(),
                "substeps={substeps}: particle tunneled through thin triangle (y={y:?})"
            );
        }
    }

    // 2. High-speed particle against a flat Heightfield (TerrainCell) at y = 0.
    let hf = Heightfield::new(3, 3, n(2), V::new(n(-2), N::ZERO, n(-2)), vec![N::ZERO; 9])
        .expect("flat heightfield");
    let hf_piece = builder.heightfield(0, hf).expect("hf piece");
    let hf_level = FixedLevel::assemble(&[hf_piece]);

    let mut hf_world = DeformableWorld::new();
    hf_world
        .add_particle(
            ParticleId(1),
            V::new(N::ZERO, N::ONE / n(4), N::ZERO),
            V::new(N::ZERO, n(-20), N::ZERO),
            N::ONE,
            radius,
        )
        .expect("fast hf particle");
    for _ in 0..10 {
        hf_world
            .step(StepConfig::default(), Some(&hf_level))
            .expect("step fast hf");
        let y = hf_world.particle(ParticleId(1)).expect("p1").position.y;
        assert!(
            y >= radius - contact_tolerance(),
            "particle tunneled through heightfield (y={y:?})"
        );
    }
}

#[test]
fn unilateral_contact_liftoff_ramp_slide_and_wall() {
    let radius = N::ONE / n(32);
    let mut builder = PieceBuilder::default();

    // 1. Upward liftoff after settling on a horizontal floor (friction = 0, damping = 0).
    let floor = builder
        .solid_box(
            0,
            V::new(N::ZERO, -N::ONE / n(2), N::ZERO),
            [
                V::new(n(4), N::ZERO, N::ZERO),
                V::new(N::ZERO, N::ONE / n(2), N::ZERO),
                V::new(N::ZERO, N::ZERO, n(4)),
            ],
        )
        .expect("floor");
    let floor_level = FixedLevel::assemble(&[floor]);

    let mut w_lift = DeformableWorld::new();
    w_lift
        .add_particle(
            ParticleId(1),
            V::new(N::ZERO, N::ONE / n(4), N::ZERO),
            V::ZERO,
            N::ONE,
            radius,
        )
        .expect("p1");
    let down_cfg = StepConfig {
        damping: N::ZERO,
        friction: N::ZERO,
        ..StepConfig::default()
    };
    for _ in 0..40 {
        w_lift
            .step(down_cfg, Some(&floor_level))
            .expect("settle on floor");
    }
    let settled_y = w_lift.particle(ParticleId(1)).expect("p1").position.y;
    assert!(
        settled_y >= radius - contact_tolerance() && settled_y < N::ONE / n(8),
        "particle should settle on floor, got y={settled_y:?}"
    );
    let up_cfg = StepConfig {
        gravity: V::new(N::ZERO, N::literal(9.81), N::ZERO),
        damping: N::ZERO,
        friction: N::ZERO,
        ..StepConfig::default()
    };
    for _ in 0..30 {
        w_lift
            .step(up_cfg, Some(&floor_level))
            .expect("lift off floor");
    }
    let lifted_y = w_lift.particle(ParticleId(1)).expect("p1").position.y;
    assert!(
        lifted_y > settled_y + N::ONE / n(2),
        "particle welded to floor on upward pull: settled={settled_y:?}, lifted={lifted_y:?}"
    );

    // 2. Frictionless 45-degree triangle ramp slide (y = x).
    let ramp_mesh = MeshSource::new(
        vec![
            V::new(n(-4), n(-4), n(-2)),
            V::new(n(4), n(4), n(-2)),
            V::new(n(4), n(4), n(2)),
            V::new(n(-4), n(-4), n(2)),
        ],
        vec![[0, 1, 2], [0, 2, 3]],
    )
    .expect("ramp mesh");
    let ramp_piece = builder
        .mesh(0, &ramp_mesh, MeshPlacement::IDENTITY)
        .expect("ramp piece");
    let ramp_level = FixedLevel::assemble(&[ramp_piece]);

    let mut w_ramp = DeformableWorld::new();
    w_ramp
        .add_particle(
            ParticleId(1),
            V::new(N::ZERO, N::ONE / n(4), N::ZERO),
            V::ZERO,
            N::ONE,
            radius,
        )
        .expect("ramp particle");
    for _ in 0..60 {
        w_ramp.step(down_cfg, Some(&ramp_level)).expect("ramp step");
        let p = w_ramp.particle(ParticleId(1)).expect("p1").position;
        // Must stay on the upper side of y = x (y - x >= 0).
        assert!(
            p.y - p.x >= -contact_tolerance(),
            "particle tunneled through 45-deg ramp: {p:?}"
        );
    }
    let ramp_end = w_ramp.particle(ParticleId(1)).expect("p1").position;
    assert!(
        ramp_end.x < -N::ONE / n(2) && ramp_end.y < -N::ONE / n(2),
        "particle stuck on frictionless 45-deg ramp: {ramp_end:?}"
    );

    // 3. Heavy load pulling a light particle across a frictionless box and falling past its side wall.
    let support = builder
        .solid_box(
            0,
            V::new(N::ZERO, N::ONE / n(2), N::ZERO),
            [
                V::new(N::ONE, N::ZERO, N::ZERO),
                V::new(N::ZERO, N::ONE / n(2), N::ZERO),
                V::new(N::ZERO, N::ZERO, N::ONE),
            ],
        )
        .expect("support box");
    let box_level = FixedLevel::assemble(&[support]);

    let mut w_pull = DeformableWorld::new();
    w_pull
        .add_particle(
            ParticleId(1),
            V::new(N::ZERO, N::ONE + radius, N::ZERO),
            V::ZERO,
            N::ONE / n(10),
            radius,
        )
        .expect("top particle");
    w_pull
        .add_particle(
            ParticleId(2),
            V::new(N::ONE + N::ONE / n(4), N::ONE + radius, N::ZERO),
            V::ZERO,
            n(10),
            radius,
        )
        .expect("heavy load");
    w_pull
        .add_distance(
            ConstraintId(1),
            [ParticleId(1), ParticleId(2)],
            N::ONE + N::ONE / n(4),
            N::ZERO,
        )
        .expect("tether");
    for _ in 0..45 {
        w_pull.step(down_cfg, Some(&box_level)).expect("pull step");
    }
    let top_pos = w_pull.particle(ParticleId(1)).expect("p1").position;
    let load_pos = w_pull.particle(ParticleId(2)).expect("p2").position;
    assert!(
        top_pos.x > N::ONE / n(2),
        "light particle welded to frictionless box top: {top_pos:?}"
    );
    assert!(
        load_pos.y < N::ZERO,
        "heavy load stuck to vertical side wall in mid-air: {load_pos:?}"
    );
}
