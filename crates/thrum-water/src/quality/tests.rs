//! WP36.1: the resolved preparation of every quality preset, on the CPU with no device.

use super::{Lowered, Preset, Selection, Setting, Support, knob_value, resolve, shape};
use crate::{Profile, Water, caustics, foam, optics, wave_quality};
use std::sync::{Arc, Mutex};
use thrum_render::contribution::{QualityKnob, QualitySettings, SceneContribution};
use thrum_sea_model::{Forcing, Spectrum, Swell};
use thrum_water_model::{Bed, Body, BodyKind, Map, Stage};

fn map() -> Map {
    let bed = Bed::new([-64.0, -64.0], 8.0, [17, 17], vec![-40.0; 17 * 17]).expect("flat bed");
    Map::prepare(
        bed,
        vec![Body {
            name: "Sea".into(),
            kind: BodyKind::Sea,
            level: 0.0,
            stage: Stage {
                min: 0.0,
                max: 0.0,
                value: 0.0,
            },
            fetch: 100_000.0,
            gains: [1.0; 4],
        }],
        thrum_water_model::Profile {
            margin_height: 0.8,
            swash_ratio: 0.7,
        },
    )
    .expect("sea map")
}

fn spectrum() -> Spectrum {
    Spectrum::build(&Forcing {
        wind_speed: 19.0,
        wind_direction: 0.0,
        fetch: 100_000.0,
        swells: vec![Swell {
            significant_height: 2.5,
            wavelength: 200.0,
            direction: 0.25,
        }],
    })
    .expect("Gale-like spectrum")
}

/// Every presentation capability, with the physical profile a craft scene uses.
fn full_profile() -> Profile {
    Profile {
        smallest_force_wavelength_m: Some(0.30),
        deep_scatter: [0.004, 0.035, 0.065],
        optics: Some(crate::Optics::default()),
        scene_mirror: true,
        underwater: true,
        caustics: true,
        shafts: true,
        query: Some(crate::query::QueryLimits {
            points: 8,
            max_age: 8,
        }),
        interaction: Some(crate::interaction::Limits {
            bodies: 4,
            impulses: 4,
            solves: 2,
        }),
        ..Profile::default()
    }
}

fn water(profile: Profile, selection: Option<Selection>) -> Water {
    let map = Arc::new(Mutex::new(map()));
    let mut water = Water::mapped(map, spectrum(), profile).expect("water");
    water.enable_foam([19.0, 0.0]).expect("foam");
    let water = water.with_crest_wind([19.0, 0.0]);
    match selection {
        Some(selection) => water.with_quality(selection),
        None => water,
    }
}

fn knobs(water: &Water) -> Vec<QualityKnob> {
    water.quality_knobs()
}

/// The declarations the water prepared before presets existed, in the order it lists them.
fn declared(profile: Profile) -> Vec<QualityKnob> {
    let settings: Vec<QualitySettings> = [
        profile
            .caustics
            .then(|| caustics::quality::settings(profile.shafts)),
        profile.optics.map(|_| optics::quality_settings()),
        profile.scene_mirror.then(optics::mirror::quality),
        Some(foam::quality()),
        Some(wave_quality::settings()),
    ]
    .into_iter()
    .flatten()
    .collect();
    settings
        .iter()
        .flat_map(|settings| settings.knobs().iter().cloned())
        .collect()
}

#[test]
fn quality_preset_none_named_is_high_and_prepares_what_the_water_did_before() {
    let profile = full_profile();
    let default = water(profile, None);
    let high = water(profile, Some(Preset::High.into()));
    assert_eq!(default.quality().asked, Selection::from(Preset::High));
    assert_eq!(default.quality().runs, Selection::from(Preset::High));
    assert_eq!(default.quality(), high.quality());
    assert_eq!(knobs(&default), declared(profile));
    assert_eq!(knobs(&high), declared(profile));
    for water in [&default, &high] {
        // Every presentation capability the profile asks for is declared, as before.
        assert!(water.profile.scene_mirror && water.profile.caustics && water.profile.shafts);
        assert!(water.spray());
        assert_eq!(
            water.secondary_view_slots().len(),
            optics::mirror::slots().len()
        );
        assert!(water.sun_path_provider().is_some());
    }
}

#[test]
fn quality_preset_ultra_holds_every_setting_at_its_highest_level() {
    let ultra = Selection::from(Preset::Ultra);
    for setting in Setting::ALL {
        assert_eq!(ultra.level(setting), setting.highest(), "{setting:?}");
        assert!(Preset::High.levels()[setting as usize] <= setting.highest());
    }
    let water = water(full_profile(), Some(Preset::Ultra.into()));
    assert_eq!(water.quality().lowered, Vec::<Lowered>::new());
    // Ultra never holds a knob below High's value.
    let high = declared(full_profile());
    for knob in knobs(&water) {
        let before = high.iter().find(|k| k.name == knob.name).expect("declared");
        let Some([normal, _, low]) = before.governor_steps else {
            assert_eq!(knob.value, before.value, "{}", knob.name);
            continue;
        };
        if low <= normal {
            assert!(knob.value >= before.value, "{}", knob.name);
        } else {
            assert!(knob.value <= before.value, "{}", knob.name);
        }
    }
    let steps = knobs(&water)
        .into_iter()
        .find(|knob| knob.name == caustics::quality::STEPS)
        .expect("shaft steps");
    assert_eq!(steps.value, *steps.range.end());
}

#[test]
fn quality_preset_keeps_the_physical_profile_and_query_bands() {
    let reference = water(full_profile(), Some(Preset::High.into()));
    let physical = |water: &Water| {
        let p = &water.profile;
        format!(
            "{:?} {} {:?} {:?} {:?} {:?} {} {:?} {} {:?} {:?} {:?} {:?}",
            p.waves,
            p.omit_waves,
            p.smallest_force_wavelength_m,
            p.deep_scatter,
            p.query,
            p.interaction,
            p.fine_interaction,
            p.carriage_period,
            p.underwater,
            water.display_only,
            water.force_heights,
            water.layer_heights,
            water
                .query
                .as_ref()
                .map(crate::query::QueryMailbox::marker_capacity),
        )
    };
    for preset in Preset::ALL {
        let water = water(full_profile(), Some(preset.into()));
        assert_eq!(physical(&water), physical(&reference), "{preset:?}");
        assert_eq!(
            format!("{:?}", water.requested.query),
            format!("{:?}", reference.requested.query)
        );
        assert_eq!(
            water.interaction.is_some(),
            reference.interaction.is_some(),
            "interaction waves are never switched off"
        );
    }
}

#[test]
fn quality_preset_absent_capability_stays_absent() {
    let profile = Profile {
        scene_mirror: false,
        caustics: false,
        shafts: false,
        ..full_profile()
    };
    for preset in Preset::ALL {
        let water = water(profile, Some(preset.into()));
        assert!(!water.profile.caustics && !water.profile.shafts && !water.profile.scene_mirror);
        assert_eq!(
            water.secondary_view_slots(),
            Vec::<thrum_render::contribution::SecondaryViewSlot>::new()
        );
        assert!(water.sun_path_provider().is_none());
        assert!(knobs(&water).iter().all(|knob| {
            !knob.name.starts_with("water.caustic")
                && !knob.name.starts_with("water.shaft")
                && !knob.name.starts_with("water.mirror")
        }));
        let absent = &water.quality().absent;
        assert!(absent.contains(&Setting::Caustics) && absent.contains(&Setting::Shafts));
        assert_eq!(water.quality().lowered, Vec::<Lowered>::new());
    }
}

#[test]
fn quality_preset_off_level_declares_no_pass_and_no_resource() {
    let low = water(full_profile(), Some(Preset::Low.into()));
    assert_eq!(low.quality().runs, Selection::from(Preset::Low));
    // Caustics, shafts and thrown water are off; reflections keep the sky and the screen's trace.
    assert!(!low.profile.caustics && !low.profile.shafts && !low.profile.scene_mirror);
    assert!(!low.spray());
    assert!(
        low.profile.optics.is_some(),
        "the screen's trace and see-through remain"
    );
    assert!(
        low.secondary_view_slots().is_empty(),
        "no mirror view is declared"
    );
    assert!(
        low.sun_path_provider()
            .expect("registered")
            .active()
            .is_none(),
        "the registered receiver has no active field"
    );
    let names: Vec<_> = knobs(&low).into_iter().map(|knob| knob.name).collect();
    assert!(names.iter().all(|name| !name.starts_with("water.caustic")
        && !name.starts_with("water.shaft")
        && !name.starts_with("water.mirror")));
    // Shafts off alone keeps the caustics and drops only the shaft knobs.
    let no_shafts = water(
        full_profile(),
        Some(Selection::default().with(Setting::Shafts, 0)),
    );
    assert!(no_shafts.profile.caustics && !no_shafts.profile.shafts);
    assert!(
        knobs(&no_shafts)
            .iter()
            .any(|knob| knob.name == caustics::quality::WINDOW)
    );
    assert!(
        knobs(&no_shafts)
            .iter()
            .all(|knob| !knob.name.starts_with("water.shaft"))
    );
    // Thrown water off alone keeps the foam.
    let dry = water(
        full_profile(),
        Some(Selection::default().with(Setting::ThrownWater, 0)),
    );
    assert!(!dry.spray() && dry.foam.is_some());
}

#[test]
fn quality_preset_level_the_device_cannot_run_resolves_to_the_highest_it_can() {
    let present = super::Present {
        optics: true,
        mirrors: true,
        caustics: true,
        shafts: true,
        foam: true,
        thrown_water: true,
    };
    let small = Support {
        max_storage_buffer_binding_size: super::CAUSTIC_RAY_BYTES - 1,
        ..Support::default()
    };
    let resolved = resolve(Preset::Ultra.into(), present, small);
    assert_eq!(resolved.asked, Selection::from(Preset::Ultra));
    assert_eq!(resolved.runs.level(Setting::Caustics), 0);
    assert_eq!(resolved.runs.level(Setting::Shafts), 0);
    assert_eq!(resolved.runs.preset(), None);
    let lowered: Vec<_> = resolved
        .lowered
        .iter()
        .map(|l| (l.setting, l.asked, l.runs))
        .collect();
    assert_eq!(
        lowered,
        [
            (Setting::Caustics, Setting::Caustics.highest(), 0),
            (Setting::Shafts, Setting::Shafts.highest(), 0)
        ]
    );
    assert!(resolved.lowered.iter().all(|l| !l.reason.is_empty()));
    for setting in Setting::ALL {
        if !matches!(setting, Setting::Caustics | Setting::Shafts) {
            assert_eq!(resolved.runs.level(setting), resolved.asked.level(setting));
        }
    }
    // A device that can run it changes nothing.
    let full = resolve(Preset::Ultra.into(), present, Support::default());
    assert_eq!(full.runs, full.asked);
    assert_eq!(full.lowered, Vec::<Lowered>::new());
}

#[test]
fn quality_preset_governor_steps_start_at_the_preset_and_never_exceed_it() {
    let profile = full_profile();
    let before = declared(profile);
    for preset in Preset::ALL {
        let water = water(profile, Some(preset.into()));
        for knob in knobs(&water) {
            let declared = before
                .iter()
                .find(|k| k.name == knob.name)
                .expect("declared");
            assert_eq!(
                knob.governor_steps.is_some(),
                declared.governor_steps.is_some()
            );
            if let (Some([normal, _, low]), Some(steps)) =
                (declared.governor_steps, knob.governor_steps)
            {
                assert_eq!(steps[0], knob.value, "{preset:?} {}", knob.name);
                for step in steps {
                    if low <= normal {
                        assert!(step <= knob.value, "{preset:?} {}", knob.name);
                    } else {
                        assert!(step >= knob.value, "{preset:?} {}", knob.name);
                    }
                    assert!(knob.range.contains(&step));
                }
            }
            if let Some(value) = knob_value(preset.into(), &knob.name) {
                assert_eq!(knob.value, value, "{preset:?} {}", knob.name);
            }
        }
    }
    // Shaping High leaves every declaration as it was.
    let high = Selection::from(Preset::High);
    for settings in [
        caustics::quality::settings(true),
        optics::quality_settings(),
        optics::mirror::quality(),
        foam::quality(),
        wave_quality::settings(),
    ] {
        assert_eq!(shape(&settings, high).knobs(), settings.knobs());
    }
}

#[test]
fn quality_preset_levels_are_ordered_and_named() {
    for pair in Preset::ALL.windows(2) {
        for setting in Setting::ALL {
            assert!(pair[0].levels()[setting as usize] <= pair[1].levels()[setting as usize]);
        }
    }
    assert_eq!(Selection::parse("Low"), Some(Preset::Low.into()));
    assert_eq!(
        Selection::parse("ultra").map(|s| s.to_string()),
        Some("ultra".into())
    );
    let custom = Selection::parse("caustics=off,shafts=2").expect("custom levels");
    assert_eq!(custom.level(Setting::Caustics), 0);
    assert_eq!(custom.level(Setting::Shafts), 2);
    assert_eq!(
        custom.level(Setting::Foam),
        Preset::High.levels()[Setting::Foam as usize]
    );
    assert_eq!(custom.preset(), None);
    assert_eq!(Selection::parse(&custom.to_string()), Some(custom));
    assert_eq!(Selection::parse("caustics=9"), None);
    assert_eq!(Selection::parse("waves=0"), None);
    assert_eq!(
        Selection::levels([2, 2, 2, 3, 3, 2, 1]).preset(),
        Some(Preset::High)
    );
}

#[test]
fn quality_preset_change_request_is_taken_at_preparation() {
    let water = water(full_profile(), Some(Preset::Ultra.into()));
    let control = water.quality_control();
    assert_eq!(control.pending(), None);
    control.request(Preset::Low);
    control.request(Preset::Medium);
    assert_eq!(control.pending(), Some(Preset::Medium.into()));
    assert_eq!(water.quality().asked, Selection::from(Preset::Ultra));
}

#[test]
fn quality_preset_live_declarations_match_launch_in_both_directions() {
    for launch in Preset::ALL {
        let mut live = water(full_profile(), Some(launch.into()));
        let mut receiver = live.sun_path_provider();
        let control = live.quality_control();
        for next in [
            Preset::Low,
            Preset::Ultra,
            Preset::Medium,
            Preset::Low,
            Preset::High,
        ] {
            let direct = water(full_profile(), Some(next.into()));
            control.request(next);
            live.stage_reprepare(receiver.as_mut());
            assert!(!live.wants_reprepare());
            assert_eq!(live.quality(), direct.quality());
            assert_eq!(knobs(&live), knobs(&direct));
            assert_eq!(
                live.secondary_view_slots().len(),
                direct.secondary_view_slots().len()
            );
            assert_eq!(receiver, direct.sun_path_provider());
            assert_eq!(
                receiver.expect("registered").active().is_some(),
                next != Preset::Low
            );
            assert_eq!(live.profile.shafts, direct.profile.shafts);
            assert_eq!(live.spray(), direct.spray());
        }
    }
}

#[test]
fn quality_preset_surf_and_flow_exclude_open_crest_spray() {
    let mut surf = map();
    surf.enable_surf(thrum_water_model::SurfProfile::default())
        .expect("surf");
    let mut flow = map();
    flow.set_flow_bands(Some(
        thrum_water_model::FlowBands::new(thrum_water_model::FlowBandsProfile::default())
            .expect("flow"),
    ));
    for mapped in [surf, flow] {
        let mut water = Water::mapped(Arc::new(Mutex::new(mapped)), spectrum(), Profile::default())
            .expect("water");
        water.enable_foam([19.0, 0.0]).expect("foam");
        let mut water = water.with_crest_wind([19.0, 0.0]).with_quality(Preset::Low);
        for preset in Preset::ALL {
            water.quality_control().request(preset);
            water.stage_reprepare(None);
            assert!(water.quality().absent.contains(&Setting::ThrownWater));
            assert!(!water.spray());
        }
    }
}

#[test]
fn plunging_crest_spray_follows_thrown_water_independently_of_wind() {
    let mut sea = map();
    sea.enable_surf(thrum_water_model::SurfProfile {
        section: thrum_water_model::BreakerSection::from_swell(
            sea.bed(),
            0.0,
            [-64.0, 0.0],
            [64.0, 0.0],
            thrum_sea_model::Component {
                wave_vector: [0.084, 0.0],
                amplitude: 1.0,
                phase: 0.0,
            },
        )
        .expect("incoming wave"),
        ..Default::default()
    })
    .expect("surf");
    let mut water =
        Water::mapped(Arc::new(Mutex::new(sea)), spectrum(), Profile::default()).expect("water");
    assert!(!water.spray());
    water.enable_foam([2.0, 0.0]).expect("foam");
    for level in [1, 0, 1] {
        water
            .quality_control()
            .request(Selection::default().with(Setting::ThrownWater, level));
        water.stage_reprepare(None);
        assert!(!water.quality().absent.contains(&Setting::ThrownWater));
        assert_eq!(water.spray(), level > 0);
    }
}

#[test]
fn river_depth_switches_only_the_presentation_intersection() {
    use crate::{flow, quality::RiverDepth};
    use thrum_render::contribution::QualityInvalidation;
    let (mut river, survey) = crate::surveyed_flow::tests::survey();
    river.add_river(survey).unwrap();
    river.set_flow_bands(Some(
        thrum_water_model::FlowBands::new(thrum_water_model::FlowBandsProfile::default())
            .expect("flow bands"),
    ));
    let shared = Arc::new(Mutex::new(river));
    let mut water =
        Water::mapped(Arc::clone(&shared), spectrum(), Profile::default()).expect("river");
    let ctl = water.quality_control();
    let depth = |water: &Water| water.flow.as_ref().expect("flow").depth();
    assert_eq!(depth(&water), RiverDepth::Full);
    let answers = || {
        let map = shared.lock().expect("map");
        (
            map.query_revision(),
            map.gauge(0),
            map.gauge_interval(0),
            [[8., 6.], [10.5, 6.], [24., 6.], [14., 6.]].map(|pt| map.sample(pt)),
        )
    };
    let unchanged = answers();
    for asked in [RiverDepth::Play, RiverDepth::Full] {
        ctl.request_river_depth(asked);
        assert!(ctl.pending().is_none());
        assert_ne!(depth(&water), asked);
        assert_eq!(
            water.commit_quality_knobs(),
            QualityInvalidation::ViewHistory
        );
        assert_eq!(depth(&water), asked);
        assert_eq!(water.commit_quality_knobs(), QualityInvalidation::None);
        assert_eq!(unchanged, answers());
    }
    assert!(water.set_quality_knob(flow::DEPTH, 2).is_err());
    water.set_quality_knob(flow::DEPTH, 0).expect("play");
    water.commit_quality_knobs();
    assert_eq!(depth(&water), RiverDepth::Play);
    assert_eq!(
        water.flow.as_ref().expect("flow").quality.knobs()[0].value,
        1
    );
}
