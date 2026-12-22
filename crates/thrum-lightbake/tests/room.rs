//! WP2.3 CPU reference room tests: regenerate and verify the tracked shared test data
//! (`tests/fixtures/light-baking/reference-room.json`) that `LIGHTING` reuses without linking
//! `thrum-lightbake`.

use std::fs;
use std::path::PathBuf;

use thrum_lightbake::{
    DependencyStability, DiffuseTerm, ExclusionReason, LightTerm, ReferenceRoomDataset,
    generate_reference_dataset,
};

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/light-baking/reference-room.json")
}

fn assert_vec3_close(a: [f64; 3], b: [f64; 3], tol: f64, label: &str) {
    for c in 0..3 {
        assert!(
            (a[c] - b[c]).abs() <= tol,
            "{label} channel {c}: {a:?} != {b:?} (tol {tol})"
        );
    }
}

fn is_positive(v: [f64; 3]) -> bool {
    v[0] > 1e-6 && v[1] > 1e-6 && v[2] > 1e-6
}

#[test]
fn regenerated_reference_matches_tracked_shared_fixture() {
    let regenerated = generate_reference_dataset().expect("generate reference room dataset");
    let path = fixture_path();

    if std::env::var_os("THRUM_UPDATE_LIGHTBAKE_FIXTURE").is_some() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create fixture dir");
        }
        let json = regenerated.to_json_pretty().expect("serialize fixture");
        fs::write(&path, format!("{json}\n")).expect("write fixture");
    }

    let raw = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read tracked fixture {}: {e}", path.display()));
    let tracked = ReferenceRoomDataset::from_json(&raw).expect("parse tracked fixture");

    assert_eq!(tracked.schema_version, regenerated.schema_version);
    assert_eq!(tracked.solver_version, regenerated.solver_version);
    assert_eq!(tracked.room, regenerated.room);
    assert_eq!(tracked.cases.len(), regenerated.cases.len());

    for (t_case, r_case) in tracked.cases.iter().zip(regenerated.cases.iter()) {
        assert_eq!(t_case.case_id, r_case.case_id);
        assert_eq!(t_case.lighting_revision, r_case.lighting_revision);
        assert_eq!(t_case.lamps, r_case.lamps);
        assert_eq!(t_case.blocker, r_case.blocker);
        assert_eq!(t_case.baked_coverage, r_case.baked_coverage);
        assert_eq!(t_case.hybrid_coverage, r_case.hybrid_coverage);
        assert_eq!(t_case.samples.len(), r_case.samples.len());
        for (ts, rs) in t_case.samples.iter().zip(r_case.samples.iter()) {
            assert_eq!(ts.sample_id, rs.sample_id);
            assert_eq!(ts.receiver_id, rs.receiver_id);
            assert_eq!(ts.per_lamp.len(), rs.per_lamp.len());
            for (lamp_id, tl) in &ts.per_lamp {
                let rl = rs.per_lamp.get(lamp_id).expect("lamp id present");
                assert_vec3_close(
                    tl.direct_diffuse,
                    rl.direct_diffuse,
                    1e-12,
                    &format!("{} {} {lamp_id} direct", t_case.case_id, ts.sample_id),
                );
                assert_vec3_close(
                    tl.indirect_diffuse,
                    rl.indirect_diffuse,
                    1e-12,
                    &format!("{} {} {lamp_id} indirect", t_case.case_id, ts.sample_id),
                );
            }
            assert_vec3_close(
                ts.joint_direct_diffuse,
                rs.joint_direct_diffuse,
                1e-12,
                &format!("{} {} joint direct", t_case.case_id, ts.sample_id),
            );
            assert_vec3_close(
                ts.joint_indirect_diffuse,
                rs.joint_indirect_diffuse,
                1e-12,
                &format!("{} {} joint indirect", t_case.case_id, ts.sample_id),
            );
        }
    }
}

#[test]
fn overlapping_lamps_sum_to_joint_and_disabled_is_zero() {
    let raw = fs::read_to_string(fixture_path()).expect("read tracked fixture");
    let dataset = ReferenceRoomDataset::from_json(&raw).expect("parse tracked fixture");

    let fixed_alone = dataset.case("fixed_lamp_alone").expect("fixed_lamp_alone");
    let moving_alone = dataset
        .case("moving_lamp_pos_a_alone")
        .expect("moving_lamp_pos_a_alone");
    let both_a = dataset.case("both_lamps_pos_a").expect("both_lamps_pos_a");

    let sp_fixed = fixed_alone.sample("floor_overlap").expect("floor_overlap");
    let sp_moving = moving_alone.sample("floor_overlap").expect("floor_overlap");
    let sp_both = both_a.sample("floor_overlap").expect("floor_overlap");

    // Each overlapping lamp alone gives nonzero direct and bounced light.
    assert!(is_positive(sp_fixed.per_lamp["fixed_lamp"].direct_diffuse));
    assert!(is_positive(
        sp_fixed.per_lamp["fixed_lamp"].indirect_diffuse
    ));
    assert!(is_positive(
        sp_moving.per_lamp["moving_lamp"].direct_diffuse
    ));
    assert!(is_positive(
        sp_moving.per_lamp["moving_lamp"].indirect_diffuse
    ));

    // Individual shares sum to the joint result for direct and indirect diffuse.
    let sum_direct = [
        sp_fixed.joint_direct_diffuse[0] + sp_moving.joint_direct_diffuse[0],
        sp_fixed.joint_direct_diffuse[1] + sp_moving.joint_direct_diffuse[1],
        sp_fixed.joint_direct_diffuse[2] + sp_moving.joint_direct_diffuse[2],
    ];
    let sum_indirect = [
        sp_fixed.joint_indirect_diffuse[0] + sp_moving.joint_indirect_diffuse[0],
        sp_fixed.joint_indirect_diffuse[1] + sp_moving.joint_indirect_diffuse[1],
        sp_fixed.joint_indirect_diffuse[2] + sp_moving.joint_indirect_diffuse[2],
    ];
    assert_vec3_close(
        sp_both.joint_direct_diffuse,
        sum_direct,
        1e-12,
        "joint direct",
    );
    assert_vec3_close(
        sp_both.joint_indirect_diffuse,
        sum_indirect,
        1e-12,
        "joint indirect",
    );

    // Disabled lamp contributes exact zero in every case.
    for case in &dataset.cases {
        for sp in &case.samples {
            let disabled = &sp.per_lamp["disabled_lamp"];
            assert_eq!(disabled.direct_diffuse, [0.0; 3]);
            assert_eq!(disabled.indirect_diffuse, [0.0; 3]);
        }
    }

    // Coverage for both_lamps_pos_a: fixed_lamp covered, moving_lamp and disabled_lamp excluded.
    assert!(
        both_a
            .baked_coverage
            .covers("floor", "fixed_lamp", DiffuseTerm::DirectDiffuse)
    );
    assert!(
        both_a
            .baked_coverage
            .covers("floor", "fixed_lamp", DiffuseTerm::IndirectDiffuse)
    );
    assert!(
        !both_a
            .baked_coverage
            .covers("floor", "moving_lamp", DiffuseTerm::DirectDiffuse)
    );
    assert!(
        both_a
            .baked_coverage
            .exclusion_reasons("floor", "moving_lamp", LightTerm::DirectDiffuse)
            .contains(&ExclusionReason::MovableSource)
    );
    assert!(
        both_a
            .baked_coverage
            .exclusion_reasons("floor", "disabled_lamp", LightTerm::DirectDiffuse)
            .contains(&ExclusionReason::SourceDisabled)
    );

    // Hybrid coverage excludes direct diffuse for fixed_lamp and keeps its indirect diffuse.
    assert!(
        !both_a
            .hybrid_coverage
            .covers("floor", "fixed_lamp", DiffuseTerm::DirectDiffuse)
    );
    assert!(
        both_a
            .hybrid_coverage
            .covers("floor", "fixed_lamp", DiffuseTerm::IndirectDiffuse)
    );
}

#[test]
fn moving_lamp_blocker_and_all_lights_off_cases() {
    let raw = fs::read_to_string(fixture_path()).expect("read tracked fixture");
    let dataset = ReferenceRoomDataset::from_json(&raw).expect("parse tracked fixture");

    let both_a = dataset.case("both_lamps_pos_a").expect("both_lamps_pos_a");
    let both_b = dataset.case("both_lamps_pos_b").expect("both_lamps_pos_b");
    let blocked = dataset
        .case("blocker_on_fixed_lamp")
        .expect("blocker_on_fixed_lamp");
    let all_off = dataset.case("all_lights_off").expect("all_lights_off");

    // Moving the movable lamp from position A to position B changes its share while fixed_lamp stays equal.
    let a_overlap = both_a.sample("floor_overlap").expect("floor_overlap");
    let b_overlap = both_b.sample("floor_overlap").expect("floor_overlap");
    assert_vec3_close(
        a_overlap.per_lamp["fixed_lamp"].direct_diffuse,
        b_overlap.per_lamp["fixed_lamp"].direct_diffuse,
        1e-12,
        "fixed lamp direct unchanged across moving lamp move",
    );
    let delta_direct = (a_overlap.per_lamp["moving_lamp"].direct_diffuse[0]
        - b_overlap.per_lamp["moving_lamp"].direct_diffuse[0])
        .abs();
    let delta_indirect = (a_overlap.per_lamp["moving_lamp"].indirect_diffuse[0]
        - b_overlap.per_lamp["moving_lamp"].indirect_diffuse[0])
        .abs();
    assert!(delta_direct > 1e-2, "moving lamp direct share must change");
    assert!(
        delta_indirect > 1e-3,
        "moving lamp indirect share must change"
    );

    // Blocker across fixed_lamp's sight line removes its direct share at floor_overlap and leaves moving_lamp visible.
    let blk_overlap = blocked.sample("floor_overlap").expect("floor_overlap");
    assert_eq!(blk_overlap.per_lamp["fixed_lamp"].direct_diffuse, [0.0; 3]);
    assert!(is_positive(
        blk_overlap.per_lamp["moving_lamp"].direct_diffuse
    ));
    assert_vec3_close(
        blk_overlap.per_lamp["moving_lamp"].direct_diffuse,
        a_overlap.per_lamp["moving_lamp"].direct_diffuse,
        1e-12,
        "moving lamp remains unobstructed by blocker",
    );
    assert!(
        !blocked
            .baked_coverage
            .covers("floor", "fixed_lamp", DiffuseTerm::DirectDiffuse)
    );
    assert!(
        blocked
            .baked_coverage
            .exclusion_reasons("floor", "fixed_lamp", LightTerm::DirectDiffuse)
            .contains(&ExclusionReason::ChangingPathDependency {
                dependency_id: "moving_blocker".into(),
                stability: DependencyStability::Movable,
            })
    );
    // Unaffected receiver still keeps fixed_lamp direct coverage.
    assert!(
        blocked
            .baked_coverage
            .covers("west_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse)
    );

    // All lights off gives exact zero everywhere and no covered terms.
    assert_eq!(all_off.baked_coverage.covered.len(), 0);
    assert_eq!(all_off.hybrid_coverage.covered.len(), 0);
    for sp in &all_off.samples {
        assert_eq!(sp.joint_direct_diffuse, [0.0; 3]);
        assert_eq!(sp.joint_indirect_diffuse, [0.0; 3]);
        assert_eq!(sp.total_diffuse, [0.0; 3]);
        for contrib in sp.per_lamp.values() {
            assert_eq!(contrib.direct_diffuse, [0.0; 3]);
            assert_eq!(contrib.indirect_diffuse, [0.0; 3]);
        }
    }
}
