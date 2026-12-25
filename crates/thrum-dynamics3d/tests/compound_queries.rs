//! WP3.1 pre-step and post-step `ColliderIndex` ray-matching tests for `thrum-dynamics3d`.

use thrum_core::{StableId, profile::Number as N};
use thrum_dynamics3d::{
    Body, BodyEntry, BodyShape, BodyStep, CompoundShape, Contacts, PartShape, PartSlot, Settings,
    ShapePart, Turn, UnitTurn, Vector3,
};
use thrum_sim3d::{RayMode, Shape, ray};

fn v(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(N::literal(x), N::literal(y), N::literal(z))
}

fn uturn(w: f32, x: f32, y: f32, z: f32) -> UnitTurn {
    UnitTurn::new(N::literal(w), N::literal(x), N::literal(y), N::literal(z)).expect("unit turn")
}

fn turn(w: f32, x: f32, y: f32, z: f32) -> Turn {
    Turn::new(N::literal(w), N::literal(x), N::literal(y), N::literal(z)).expect("turn")
}

fn asymmetric_compound(reversed_parts: bool) -> CompoundShape {
    let mut parts = [
        ShapePart {
            id: 30,
            shape: PartShape::Cuboid {
                half_extents: v(0.35, 0.2, 0.45),
            },
            offset: v(0.9, -0.35, 0.4),
            turn: uturn(0.8, 0.2, -0.4, 0.3),
        },
        ShapePart {
            id: 10,
            shape: PartShape::Sphere {
                radius: N::literal(0.3),
            },
            offset: v(-0.75, 0.45, -0.2),
            turn: uturn(0.9, -0.1, 0.3, 0.2),
        },
        ShapePart {
            id: 20,
            shape: PartShape::Capsule {
                half_height: N::literal(0.45),
                radius: N::literal(0.18),
            },
            offset: v(0.1, 0.65, -0.55),
            turn: uturn(0.6, 0.5, 0.4, -0.3),
        },
    ];
    if reversed_parts {
        parts.reverse();
    }
    CompoundShape::new(&parts).expect("valid three-part compound")
}

fn shape_centre(shape: Shape) -> Vector3 {
    match shape {
        Shape::Sphere { center, .. } | Shape::Cuboid { center, .. } => center,
        Shape::Capsule { ends, .. } => (ends[0] + ends[1]) * (N::ONE / N::from_i32(2)),
        Shape::Triangle { corners } => corners[0],
        Shape::Hull { center, .. } => center,
    }
}

fn build_scene(reversed_bodies: bool, reversed_parts: bool) -> Vec<BodyEntry> {
    let mut dynamic = Body::solid(
        BodyShape::Compound(asymmetric_compound(reversed_parts)),
        N::literal(2.0),
        v(0.0, 4.0, 0.0),
        turn(0.85, 0.25, -0.35, 0.3),
    )
    .expect("valid compound dynamic body");
    dynamic.linear = v(18.0, -4.0, 6.0);
    dynamic.angular = v(3.0, -4.5, 2.5);

    let mut kinematic = Body::kinematic(
        BodyShape::Capsule {
            half_height: N::literal(0.5),
            radius: N::literal(0.25),
        },
        v(-12.0, 0.0, 0.0),
        Turn::IDENTITY,
    )
    .expect("valid kinematic capsule");
    kinematic.linear = v(0.0, 12.0, 0.0);
    kinematic.angular = v(0.0, 2.0, 0.0);

    let static_body = Body::fixed(
        BodyShape::Cuboid {
            half_extents: v(0.8, 0.6, 0.7),
        },
        v(15.0, -2.0, -5.0),
        turn(0.9, 0.0, 0.4, 0.0),
    )
    .expect("valid static cuboid");

    let mut entries = vec![
        BodyEntry {
            id: StableId(300),
            body: static_body,
        },
        BodyEntry {
            id: StableId(100),
            body: dynamic,
        },
        BodyEntry {
            id: StableId(200),
            body: kinematic,
        },
    ];
    if reversed_bodies {
        entries.reverse();
    }
    entries
}

#[test]
fn pre_and_post_step_rays_match_exact_placed_parts_and_track_motion() {
    let mut bodies = build_scene(false, false);
    let mut contacts = Contacts::new();
    let mut step = BodyStep::new();
    let settings = Settings {
        tick: N::literal(0.25),
        substeps: 4,
        gravity: v(0.0, -9.81, 0.0),
        ..Settings::default()
    };

    // Place pre-step world parts directly for comparison.
    let compound_entry_pre = bodies
        .iter()
        .find(|e| e.id == StableId(100))
        .expect("compound body")
        .clone();
    let mut pre_parts = Vec::new();
    compound_entry_pre
        .body
        .shape()
        .place_parts(
            compound_entry_pre.body.position,
            compound_entry_pre.body.turn,
            &mut pre_parts,
        )
        .expect("pre-step place_parts");

    // Step on a clone to know the post-step poses so we can test pre-step miss on post-step rays.
    let mut post_bodies = bodies.clone();
    let mut post_contacts = Contacts::new();
    let mut post_step = BodyStep::new();
    post_step
        .step(&settings, &mut post_bodies, &mut post_contacts)
        .expect("preview step");
    let compound_entry_post = post_bodies
        .iter()
        .find(|e| e.id == StableId(100))
        .expect("compound body post");
    let mut post_parts = Vec::new();
    compound_entry_post
        .body
        .shape()
        .place_parts(
            compound_entry_post.body.position,
            compound_entry_post.body.turn,
            &mut post_parts,
        )
        .expect("post-step place_parts");

    // Build pre-step index and check every pre-step ray hits bit-for-bit, while post-step rays miss.
    step.rebuild_index(&bodies).expect("pre-step rebuild_index");
    let mut hits = Vec::new();
    for (pre_part, post_part) in pre_parts.iter().zip(post_parts.iter()) {
        assert_eq!(pre_part.part_id, post_part.part_id);
        let pre_center = shape_centre(pre_part.shape);
        let pre_start = pre_center - v(0.0, 0.0, 5.0);
        let motion = v(0.0, 0.0, 10.0);
        let direct_pre = ray(pre_start, motion, pre_part.shape)
            .expect("valid ray")
            .expect("direct pre ray hits");

        step.index()
            .ray(pre_start, motion, RayMode::All, None, &mut hits)
            .expect("index pre ray");
        let matched = hits
            .iter()
            .find(|h| {
                step.resolve_slot(h.slot)
                    == Some(PartSlot {
                        body_id: StableId(100),
                        part_id: pre_part.part_id,
                    })
            })
            .expect("index pre ray hits compound part");
        assert_eq!(matched.hit, direct_pre);

        // Ray through the post-step pose misses before the step.
        let post_center = shape_centre(post_part.shape);
        let post_start = post_center - v(0.0, 0.0, 5.0);
        step.index()
            .ray(post_start, motion, RayMode::All, None, &mut hits)
            .expect("index post ray before step");
        assert!(
            hits.iter().all(|h| {
                step.resolve_slot(h.slot)
                    != Some(PartSlot {
                        body_id: StableId(100),
                        part_id: pre_part.part_id,
                    })
            }),
            "part {} should not be at its post-step pose before the step",
            pre_part.part_id
        );
    }

    // Now step the world and rebuild the post-step index.
    step.step(&settings, &mut bodies, &mut contacts)
        .expect("step succeeds");
    step.rebuild_index(&bodies)
        .expect("post-step rebuild_index");

    for (pre_part, post_part) in pre_parts.iter().zip(post_parts.iter()) {
        let motion = v(0.0, 0.0, 10.0);
        // Pre-step ray now misses the moved & rotated compound part.
        let pre_start = shape_centre(pre_part.shape) - v(0.0, 0.0, 5.0);
        step.index()
            .ray(pre_start, motion, RayMode::All, None, &mut hits)
            .expect("index pre ray after step");
        assert!(
            hits.iter().all(|h| {
                step.resolve_slot(h.slot)
                    != Some(PartSlot {
                        body_id: StableId(100),
                        part_id: pre_part.part_id,
                    })
            }),
            "part {} should have moved clear of its pre-step pose",
            pre_part.part_id
        );

        // Post-step ray hits bit-for-bit with direct thrum_sim3d::ray.
        let post_start = shape_centre(post_part.shape) - v(0.0, 0.0, 5.0);
        let direct_post = ray(post_start, motion, post_part.shape)
            .expect("valid direct post ray")
            .expect("direct post ray hits");
        step.index()
            .ray(post_start, motion, RayMode::All, None, &mut hits)
            .expect("index post ray after step");
        let matched = hits
            .iter()
            .find(|h| {
                step.resolve_slot(h.slot)
                    == Some(PartSlot {
                        body_id: StableId(100),
                        part_id: post_part.part_id,
                    })
            })
            .expect("index post ray hits moved compound part");
        assert_eq!(matched.hit, direct_post);
    }

    // Kinematic body moved up by 3.0 m; static body stayed put.
    let kin = bodies
        .iter()
        .find(|e| e.id == StableId(200))
        .expect("kinematic");
    let mut kin_parts = Vec::new();
    kin.body
        .shape()
        .place_parts(kin.body.position, kin.body.turn, &mut kin_parts)
        .expect("kin place");
    let kin_start = shape_centre(kin_parts[0].shape) - v(0.0, 0.0, 5.0);
    let direct_kin = ray(kin_start, v(0.0, 0.0, 10.0), kin_parts[0].shape)
        .expect("kin ray")
        .expect("kin hit");
    step.index()
        .ray(
            kin_start,
            v(0.0, 0.0, 10.0),
            RayMode::First,
            None,
            &mut hits,
        )
        .expect("index kin ray");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].hit, direct_kin);
    assert_eq!(
        step.resolve_slot(hits[0].slot),
        Some(PartSlot {
            body_id: StableId(200),
            part_id: 0
        })
    );
}

#[test]
fn reversing_body_and_part_order_leaves_index_and_rays_unchanged() {
    let mut bodies_fwd = build_scene(false, false);
    let mut bodies_rev = build_scene(true, true);
    let mut contacts_fwd = Contacts::new();
    let mut contacts_rev = Contacts::new();
    let mut step_fwd = BodyStep::new();
    let mut step_rev = BodyStep::new();
    let settings = Settings::default();

    for _ in 0..5 {
        step_fwd
            .step(&settings, &mut bodies_fwd, &mut contacts_fwd)
            .expect("step fwd");
        step_rev
            .step(&settings, &mut bodies_rev, &mut contacts_rev)
            .expect("step rev");
    }

    step_fwd.rebuild_index(&bodies_fwd).expect("rebuild fwd");
    step_rev.rebuild_index(&bodies_rev).expect("rebuild rev");

    assert_eq!(step_fwd.slots(), step_rev.slots());

    let mut placed = Vec::new();
    let entry = bodies_fwd
        .iter()
        .find(|e| e.id == StableId(100))
        .expect("compound");
    entry
        .body
        .shape()
        .place_parts(entry.body.position, entry.body.turn, &mut placed)
        .expect("place");

    let mut hits_fwd = Vec::new();
    let mut hits_rev = Vec::new();
    for part in placed {
        let start = shape_centre(part.shape) - v(0.0, 0.0, 5.0);
        let motion = v(0.0, 0.0, 10.0);
        step_fwd
            .index()
            .ray(start, motion, RayMode::All, None, &mut hits_fwd)
            .expect("ray fwd");
        step_rev
            .index()
            .ray(start, motion, RayMode::All, None, &mut hits_rev)
            .expect("ray rev");
        assert_eq!(hits_fwd, hits_rev);
        assert_ne!(hits_fwd.len(), 0);
    }
}
