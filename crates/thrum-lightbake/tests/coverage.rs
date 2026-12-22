//! WP2.2 CPU coverage record round-trip and transport-path exclusion tests.

use thrum_asset::ContentHash;
use thrum_lightbake::{
    BakeMode, CoverageRecord, DependencyStability, DiffuseTerm, ExclusionReason, LightSourceDecl,
    LightTerm, PathDependencyDecl, PathKind, ReceiverDecl, SceneBakePolicy, SceneLightingDecl,
    SourceKind, TermSeparation, TransportPathDecl, evaluate_eligibility,
};

fn two_wall_scene() -> SceneLightingDecl {
    let rev = ContentHash::of(b"wp2-coverage-paths-v1");
    let mut scene = SceneLightingDecl::new("corridor_room", rev);
    scene.policy = SceneBakePolicy {
        mode: BakeMode::Baked,
        direct_diffuse_safe: true,
    };
    scene.sources.push(LightSourceDecl::static_source(
        "fixed_lamp",
        SourceKind::Lamp,
    ));
    scene
        .receivers
        .push(ReceiverDecl::static_receiver("target_wall"));
    scene
        .receivers
        .push(ReceiverDecl::static_receiver("independent_wall"));

    scene.dependencies.push(PathDependencyDecl {
        id: "stone_floor".into(),
        stability: DependencyStability::Static,
    });
    scene.dependencies.push(PathDependencyDecl {
        id: "side_column".into(),
        stability: DependencyStability::Static,
    });

    // Target wall reached directly and by bounce.
    scene.transport_paths.push(TransportPathDecl {
        path_id: "lamp_to_target_direct".into(),
        receiver_id: "target_wall".into(),
        source_id: "fixed_lamp".into(),
        term: DiffuseTerm::DirectDiffuse,
        kind: PathKind::Direct,
        dependency_ids: vec![],
    });
    scene.transport_paths.push(TransportPathDecl {
        path_id: "lamp_to_target_bounce".into(),
        receiver_id: "target_wall".into(),
        source_id: "fixed_lamp".into(),
        term: DiffuseTerm::IndirectDiffuse,
        kind: PathKind::IndirectBounce,
        dependency_ids: vec!["stone_floor".into()],
    });

    // Independent stable receiver reached directly and by bounce over static geometry.
    scene.transport_paths.push(TransportPathDecl {
        path_id: "lamp_to_independent_direct".into(),
        receiver_id: "independent_wall".into(),
        source_id: "fixed_lamp".into(),
        term: DiffuseTerm::DirectDiffuse,
        kind: PathKind::Direct,
        dependency_ids: vec![],
    });
    scene.transport_paths.push(TransportPathDecl {
        path_id: "lamp_to_independent_bounce".into(),
        receiver_id: "independent_wall".into(),
        source_id: "fixed_lamp".into(),
        term: DiffuseTerm::IndirectDiffuse,
        kind: PathKind::IndirectBounce,
        dependency_ids: vec!["side_column".into()],
    });

    scene
}

#[test]
fn coverage_record_round_trips_scene_revision_terms_and_paths() {
    let scene = two_wall_scene();
    let record = evaluate_eligibility(&scene).expect("evaluate baseline scene");

    let json = record.to_json_pretty().expect("serialize coverage record");
    let decoded = CoverageRecord::from_json(&json).expect("deserialize coverage record");
    assert_eq!(decoded, record);
    assert_eq!(decoded.scene_id, "corridor_room");
    assert_eq!(decoded.lighting_revision, scene.lighting_revision);

    let direct = decoded
        .covered_entry("target_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse)
        .expect("direct term covered");
    assert_eq!(direct.transport_paths.len(), 1);
    assert_eq!(direct.transport_paths[0].path_id, "lamp_to_target_direct");
    assert_eq!(direct.transport_paths[0].kind, PathKind::Direct);

    let indirect = decoded
        .covered_entry("target_wall", "fixed_lamp", DiffuseTerm::IndirectDiffuse)
        .expect("indirect term covered");
    assert_eq!(indirect.transport_paths.len(), 1);
    assert_eq!(indirect.transport_paths[0].path_id, "lamp_to_target_bounce");
    assert_eq!(indirect.transport_paths[0].kind, PathKind::IndirectBounce);
    assert_eq!(
        indirect.transport_paths[0].dependency_ids,
        vec!["stone_floor"]
    );

    // Tampered record claiming specular must be rejected on deserialization.
    let mut bad = decoded;
    bad.covers_specular = true;
    let bad_json = serde_json::to_string(&bad).expect("raw json");
    assert!(CoverageRecord::from_json(&bad_json).is_err());
}

#[test]
fn openable_door_on_direct_path_excludes_only_direct_before_any_change() {
    let mut scene = two_wall_scene();
    scene.dependencies.push(PathDependencyDecl {
        id: "hall_door".into(),
        stability: DependencyStability::Openable,
    });
    scene
        .transport_paths
        .iter_mut()
        .find(|p| p.path_id == "lamp_to_target_direct")
        .expect("direct path")
        .dependency_ids
        .push("hall_door".into());

    let record = evaluate_eligibility(&scene).expect("evaluate door on direct path");

    // Direct term on target_wall is already excluded; indirect bounce remains covered.
    assert!(!record.covers("target_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse));
    assert!(record.covers("target_wall", "fixed_lamp", DiffuseTerm::IndirectDiffuse));
    assert!(
        record
            .exclusion_reasons("target_wall", "fixed_lamp", LightTerm::DirectDiffuse)
            .contains(&ExclusionReason::ChangingPathDependency {
                dependency_id: "hall_door".into(),
                stability: DependencyStability::Openable,
            })
    );

    // Independent stable receiver keeps both terms.
    assert!(record.covers("independent_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse));
    assert!(record.covers(
        "independent_wall",
        "fixed_lamp",
        DiffuseTerm::IndirectDiffuse
    ));
}

#[test]
fn breakable_surface_on_bounce_excludes_only_indirect_before_breaking() {
    let mut scene = two_wall_scene();
    scene.dependencies.push(PathDependencyDecl {
        id: "breakable_partition".into(),
        stability: DependencyStability::Breakable,
    });
    scene
        .transport_paths
        .iter_mut()
        .find(|p| p.path_id == "lamp_to_target_bounce")
        .expect("bounce path")
        .dependency_ids
        .push("breakable_partition".into());

    let record = evaluate_eligibility(&scene).expect("evaluate breakable bounce");

    assert!(record.covers("target_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse));
    assert!(!record.covers("target_wall", "fixed_lamp", DiffuseTerm::IndirectDiffuse));
    assert!(
        record
            .exclusion_reasons("target_wall", "fixed_lamp", LightTerm::IndirectDiffuse)
            .contains(&ExclusionReason::ChangingPathDependency {
                dependency_id: "breakable_partition".into(),
                stability: DependencyStability::Breakable,
            })
    );

    // Independent stable receiver keeps both terms.
    assert!(record.covers("independent_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse));
    assert!(record.covers(
        "independent_wall",
        "fixed_lamp",
        DiffuseTerm::IndirectDiffuse
    ));
}

#[test]
fn procedural_surface_on_bounce_excludes_only_indirect_before_change() {
    let mut scene = two_wall_scene();
    scene.dependencies.push(PathDependencyDecl {
        id: "procedural_mosaic".into(),
        stability: DependencyStability::Procedural,
    });
    scene
        .transport_paths
        .iter_mut()
        .find(|p| p.path_id == "lamp_to_target_bounce")
        .expect("bounce path")
        .dependency_ids
        .push("procedural_mosaic".into());

    let record = evaluate_eligibility(&scene).expect("evaluate procedural bounce");

    assert!(record.covers("target_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse));
    assert!(!record.covers("target_wall", "fixed_lamp", DiffuseTerm::IndirectDiffuse));
    assert!(
        record
            .exclusion_reasons("target_wall", "fixed_lamp", LightTerm::IndirectDiffuse)
            .contains(&ExclusionReason::ChangingPathDependency {
                dependency_id: "procedural_mosaic".into(),
                stability: DependencyStability::Procedural,
            })
    );

    // Independent stable receiver keeps both terms.
    assert!(record.covers("independent_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse));
    assert!(record.covers(
        "independent_wall",
        "fixed_lamp",
        DiffuseTerm::IndirectDiffuse
    ));
}

#[test]
fn unknown_dependency_stays_live_and_non_separable_receiver_has_no_coverage() {
    let mut scene = two_wall_scene();

    // Unknown dependency on target_wall's bounce path (undeclared ID).
    scene
        .transport_paths
        .iter_mut()
        .find(|p| p.path_id == "lamp_to_target_bounce")
        .expect("bounce path")
        .dependency_ids
        .push("mystery_shutter".into());

    // Explicit Unknown stability dependency on target_wall's direct path.
    scene.dependencies.push(PathDependencyDecl {
        id: "unclassified_screen".into(),
        stability: DependencyStability::Unknown,
    });
    scene
        .transport_paths
        .iter_mut()
        .find(|p| p.path_id == "lamp_to_target_direct")
        .expect("direct path")
        .dependency_ids
        .push("unclassified_screen".into());

    // Receiver whose live and covered terms cannot be separated.
    let mut non_separable = ReceiverDecl::static_receiver("blended_shader_wall");
    non_separable.term_separation = TermSeparation::CannotSeparate;
    scene.receivers.push(non_separable);

    let record = evaluate_eligibility(&scene).expect("evaluate unknown and non-separable");

    assert!(!record.covers("target_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse));
    assert!(
        record
            .exclusion_reasons("target_wall", "fixed_lamp", LightTerm::DirectDiffuse)
            .contains(&ExclusionReason::UnknownPathDependency {
                dependency_id: "unclassified_screen".into(),
            })
    );

    assert!(!record.covers("target_wall", "fixed_lamp", DiffuseTerm::IndirectDiffuse));
    assert!(
        record
            .exclusion_reasons("target_wall", "fixed_lamp", LightTerm::IndirectDiffuse)
            .contains(&ExclusionReason::UnknownPathDependency {
                dependency_id: "mystery_shutter".into(),
            })
    );

    assert!(record.receiver_is_wholly_dynamic("blended_shader_wall"));
    assert_eq!(record.covered_for_receiver("blended_shader_wall").len(), 0);
    for term in [LightTerm::DirectDiffuse, LightTerm::IndirectDiffuse] {
        assert!(
            record
                .exclusion_reasons("blended_shader_wall", "fixed_lamp", term)
                .contains(&ExclusionReason::NonSeparableReceiver)
        );
    }

    // Independent stable receiver keeps both terms.
    assert!(record.covers("independent_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse));
    assert!(record.covers(
        "independent_wall",
        "fixed_lamp",
        DiffuseTerm::IndirectDiffuse
    ));
}
