//! WP2.1 CPU eligibility tests: lighting modes, direct diffuse permission, mobility/change
//! exclusions with reasons, and strict exclusion of highlights and reflections.

use thrum_asset::ContentHash;
use thrum_lightbake::{
    BakeMode, DiffuseTerm, ExclusionReason, LightSourceDecl, LightTerm, Mobility, ReceiverDecl,
    SceneBakePolicy, SceneLightingDecl, SourceKind, evaluate_eligibility,
};

fn base_room_scene(policy: SceneBakePolicy) -> SceneLightingDecl {
    let rev = ContentHash::of(b"wp2-eligibility-room-v1");
    let mut scene = SceneLightingDecl::new("eligibility_room", rev);
    scene.policy = policy;
    scene.sources.push(LightSourceDecl::static_source(
        "fixed_lamp",
        SourceKind::Lamp,
    ));
    scene.sources.push(LightSourceDecl::static_source(
        "emissive_panel",
        SourceKind::EmissiveSurface,
    ));
    scene
        .receivers
        .push(ReceiverDecl::static_receiver("static_wall"));
    scene
}

#[test]
fn default_and_explicit_dynamic_modes_cover_nothing() {
    let default_scene = base_room_scene(SceneBakePolicy::default());
    assert_eq!(default_scene.policy.mode, BakeMode::Dynamic);
    let default_record = evaluate_eligibility(&default_scene).expect("evaluate default dynamic");
    assert_eq!(default_record.covered.len(), 0);
    assert!(!default_record.covers_specular);
    for source in ["fixed_lamp", "emissive_panel"] {
        for term in [LightTerm::DirectDiffuse, LightTerm::IndirectDiffuse] {
            assert!(
                default_record
                    .exclusion_reasons("static_wall", source, term)
                    .contains(&ExclusionReason::DynamicMode)
            );
        }
    }

    let explicit_dynamic = base_room_scene(SceneBakePolicy {
        mode: BakeMode::Dynamic,
        direct_diffuse_safe: true,
    });
    let explicit_record =
        evaluate_eligibility(&explicit_dynamic).expect("evaluate explicit dynamic");
    assert_eq!(explicit_record.covered.len(), 0);
    assert!(
        explicit_record
            .exclusion_reasons("static_wall", "fixed_lamp", LightTerm::DirectDiffuse)
            .contains(&ExclusionReason::DynamicMode)
    );
}

#[test]
fn baked_mode_requires_explicit_direct_diffuse_permission() {
    // With direct diffuse explicitly safe, baked mode covers both sources' direct and indirect.
    let permitted = base_room_scene(SceneBakePolicy {
        mode: BakeMode::Baked,
        direct_diffuse_safe: true,
    });
    let permitted_record = evaluate_eligibility(&permitted).expect("evaluate baked permitted");
    for source in ["fixed_lamp", "emissive_panel"] {
        assert!(permitted_record.covers("static_wall", source, DiffuseTerm::DirectDiffuse));
        assert!(permitted_record.covers("static_wall", source, DiffuseTerm::IndirectDiffuse));
    }

    // Withdraw permission: direct diffuse stays live with reason; indirect remains covered.
    let withdrawn = base_room_scene(SceneBakePolicy {
        mode: BakeMode::Baked,
        direct_diffuse_safe: false,
    });
    let withdrawn_record = evaluate_eligibility(&withdrawn).expect("evaluate baked withdrawn");
    for source in ["fixed_lamp", "emissive_panel"] {
        assert!(!withdrawn_record.covers("static_wall", source, DiffuseTerm::DirectDiffuse));
        assert!(withdrawn_record.covers("static_wall", source, DiffuseTerm::IndirectDiffuse));
        assert!(
            withdrawn_record
                .exclusion_reasons("static_wall", source, LightTerm::DirectDiffuse)
                .contains(&ExclusionReason::DirectDiffuseNotPermitted)
        );
    }
}

#[test]
fn hybrid_mode_covers_only_stable_indirect_even_with_direct_permission() {
    let hybrid = base_room_scene(SceneBakePolicy {
        mode: BakeMode::Hybrid,
        direct_diffuse_safe: true,
    });
    let record = evaluate_eligibility(&hybrid).expect("evaluate hybrid");
    for source in ["fixed_lamp", "emissive_panel"] {
        assert!(!record.covers("static_wall", source, DiffuseTerm::DirectDiffuse));
        assert!(record.covers("static_wall", source, DiffuseTerm::IndirectDiffuse));
        assert!(
            record
                .exclusion_reasons("static_wall", source, LightTerm::DirectDiffuse)
                .contains(&ExclusionReason::HybridExcludesDirect)
        );
    }
}

#[test]
fn dynamic_sources_and_receivers_are_excluded_with_reasons() {
    let mut scene = base_room_scene(SceneBakePolicy {
        mode: BakeMode::Baked,
        direct_diffuse_safe: true,
    });

    // Moving lamp held still: declared movable, never inferred static.
    scene.sources.push(LightSourceDecl::movable_source(
        "moving_lamp_held_still",
        SourceKind::Lamp,
    ));

    // Scripted change of emission on an otherwise static emissive panel.
    let mut scripted_panel =
        LightSourceDecl::static_source("scripted_emissive", SourceKind::EmissiveSurface);
    scripted_panel.scripted_change = true;
    scene.sources.push(scripted_panel);

    // Moving Sun.
    scene.sources.push(LightSourceDecl::movable_source(
        "moving_sun",
        SourceKind::Sun,
    ));

    // Movable receiver and receiver of unknown mobility.
    scene
        .receivers
        .push(ReceiverDecl::movable_receiver("movable_prop"));
    let unknown_receiver = ReceiverDecl::unknown_mobility_receiver("unknown_surface");
    assert_eq!(unknown_receiver.mobility, Mobility::Unknown);
    scene.receivers.push(unknown_receiver);

    let record = evaluate_eligibility(&scene).expect("evaluate mixed dynamic scene");

    // Static wall still covers fixed_lamp and emissive_panel.
    assert!(record.covers("static_wall", "fixed_lamp", DiffuseTerm::DirectDiffuse));
    assert!(record.covers(
        "static_wall",
        "emissive_panel",
        DiffuseTerm::IndirectDiffuse
    ));

    // Each ineligible source is excluded on static_wall with its specific reason.
    for term in [LightTerm::DirectDiffuse, LightTerm::IndirectDiffuse] {
        assert!(!record.covers_light_term("static_wall", "moving_lamp_held_still", term));
        assert!(
            record
                .exclusion_reasons("static_wall", "moving_lamp_held_still", term)
                .contains(&ExclusionReason::MovableSource)
        );

        assert!(!record.covers_light_term("static_wall", "scripted_emissive", term));
        assert!(
            record
                .exclusion_reasons("static_wall", "scripted_emissive", term)
                .contains(&ExclusionReason::ScriptedSourceChange)
        );

        assert!(!record.covers_light_term("static_wall", "moving_sun", term));
        assert!(
            record
                .exclusion_reasons("static_wall", "moving_sun", term)
                .contains(&ExclusionReason::MovableSource)
        );
    }

    // Movable receiver and unknown-mobility receiver have no coverage and carry reasons.
    assert!(record.receiver_is_wholly_dynamic("movable_prop"));
    assert!(record.receiver_is_wholly_dynamic("unknown_surface"));
    for term in [LightTerm::DirectDiffuse, LightTerm::IndirectDiffuse] {
        assert!(
            record
                .exclusion_reasons("movable_prop", "fixed_lamp", term)
                .contains(&ExclusionReason::MovableReceiver)
        );
        assert!(
            record
                .exclusion_reasons("unknown_surface", "fixed_lamp", term)
                .contains(&ExclusionReason::UnknownReceiverMobility)
        );
    }
}

#[test]
fn no_mode_claims_highlights_or_reflections() {
    let policies = [
        SceneBakePolicy::default(),
        SceneBakePolicy {
            mode: BakeMode::Dynamic,
            direct_diffuse_safe: true,
        },
        SceneBakePolicy {
            mode: BakeMode::Baked,
            direct_diffuse_safe: true,
        },
        SceneBakePolicy {
            mode: BakeMode::Baked,
            direct_diffuse_safe: false,
        },
        SceneBakePolicy {
            mode: BakeMode::Hybrid,
            direct_diffuse_safe: true,
        },
    ];

    for policy in policies {
        let scene = base_room_scene(policy);
        let record = evaluate_eligibility(&scene).expect("evaluate policy");
        assert!(!record.covers_specular);
        for source in ["fixed_lamp", "emissive_panel"] {
            for view_term in [LightTerm::SpecularHighlight, LightTerm::Reflection] {
                assert!(!record.covers_light_term("static_wall", source, view_term));
                assert!(
                    record
                        .exclusion_reasons("static_wall", source, view_term)
                        .contains(&ExclusionReason::ViewDependentSpecular)
                );
            }
        }
    }
}
