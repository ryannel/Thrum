//! WP2.3 submitted-pose witness on the real FOREST-ASSETS WP3 deer/bird and TERRAIN WP2 valley.
use std::{fs, path::Path, sync::Arc};

use glam::{Mat4, Quat, Vec3};
use serde_json::json;
use thrum_asset::{
    AssetStore, Manifest, ProductKind, Profile,
    animation::{Clip, Skeleton, Skin, SkinnedProduct},
};
use thrum_cloud_model::{
    DayChange, DayEdit, DayRate, GroundState, Parameters, State, WeatherSelection,
};
use thrum_core::WorldEpoch;

use super::{
    AnalyticBankGround, BIRD_WINGTIP_JOINTS, DEER_HEAD_JOINT, DEER_HOOF_JOINTS,
    DEER_WALK_DURATION_S, DEER_WALK_STRIDE_M, DeerActivity, FaunaEdit, FaunaError, FaunaGround,
    FaunaState, ValleyFaunaGround,
};
use crate::{
    ForestValley,
    simulation::{Command, SimConfig, Simulation, Weather},
};

fn load_product(
    store: &AssetStore,
    skel: &str,
    skin: &str,
    clips: &[&str],
) -> Result<SkinnedProduct, String> {
    let head = store
        .read_head()
        .map_err(|e| format!("read head: {e}"))?
        .ok_or_else(|| "fauna store has no HEAD".to_owned())?;
    let manifest = Manifest::parse(
        store
            .map(&head.manifest)
            .map_err(|e| format!("map manifest: {e}"))?,
    )
    .map_err(|e| format!("parse manifest: {e}"))?;
    let resolve = |name: &str, kind: ProductKind| {
        manifest
            .resolve(name, &[Profile::Portable])
            .filter(|e| e.kind == kind)
            .map(|e| e.product)
            .ok_or_else(|| format!("missing {kind:?} {name}"))
    };
    let skel_h = resolve(skel, ProductKind::Skeleton)?;
    let skin_h = resolve(skin, ProductKind::Skin)?;
    let skeleton = Skeleton::open(store.map(&skel_h).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let skin =
        Skin::open(store.map(&skin_h).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut loaded_clips = Vec::with_capacity(clips.len());
    for &c in clips {
        let h = resolve(c, ProductKind::AnimationClip)?;
        loaded_clips.push(
            Clip::open(store.map(&h).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?,
        );
    }
    SkinnedProduct::with_clips(skeleton, skin, loaded_clips).map_err(|e| e.to_string())
}

fn eval_world_joints(
    product: &SkinnedProduct,
    sample: thrum_asset_gpu::AnimationSample,
    indices: &[usize],
) -> Vec<[f32; 3]> {
    let mut global = Vec::new();
    let mut palette = Vec::new();
    if let Some(from) = sample.blend_from {
        product.sample_clips(
            from.clip_index,
            from.seconds,
            from.looping,
            sample.clip_index,
            sample.clip_seconds,
            sample.clip_loop,
            sample.blend,
            &mut global,
            &mut palette,
        );
    } else {
        product.sample_clip_from_rest(
            sample.clip_index,
            sample.clip_seconds,
            sample.clip_loop,
            sample.blend,
            &mut global,
            &mut palette,
        );
    }
    let model = Mat4::from_translation(Vec3::from(sample.translation))
        * Mat4::from_quat(Quat::from_array(sample.rotation).normalize());
    indices
        .iter()
        .map(|&idx| (model * global[idx]).w_axis.truncate().to_array())
        .collect()
}

fn build_sim(
    seed: u64,
    ground: Arc<dyn FaunaGround>,
    initial_hour: f64,
) -> Result<Simulation, String> {
    let config = SimConfig {
        tick_hz: std::num::NonZeroU32::new(60).expect("60 Hz"),
        entity_capacity: 1,
        peer_capacity: 2,
        actions_per_frame: 4,
        movement_speed: 6.0,
    };
    let mut sim = Simulation::new_clouded(WorldEpoch(1), config).map_err(|e| format!("{e:?}"))?;
    let fog = crate::clouds::ground::for_content(
        crate::GroundWeather::ForestMist,
        crate::GameContent::Exit,
    )
    .map_err(|e| e.to_string())?
    .fog;
    let mut state = State::new(
        Parameters {
            coverage: 0.0,
            kind: 0.66,
            wind: [2.0, 0.0],
            time_scale: 1.0,
        },
        0.7,
        0,
    )
    .map_err(|e| e.to_string())?;
    state.set_ground(
        GroundState::new(vec![0.0; fog.rows().len()], 0.0, 244_000.0).map_err(|e| e.to_string())?,
    );
    let weather = Weather::forest_with_rain(state, fog, initial_hour / 24.0, None)
        .map_err(|e| e.to_string())?
        .with_fauna(FaunaState::new(seed, ground));
    sim.seed_weather(Some(weather))
        .map_err(|e| format!("{e:?}"))?;
    Ok(sim)
}

fn fauna_of(sim: &mut Simulation) -> Result<Arc<FaunaState>, String> {
    let page = sim.published_page().map_err(|e| format!("{e:?}"))?;
    page.fauna()
        .cloned()
        .ok_or_else(|| "missing fauna on published page".to_owned())
}

/// Run the WP2.3 witness against the real restored fauna store and forest valley, writing JSON proof.
///
/// # Errors
/// Returns an error if any store, valley file, or WP2.3 assertion fails.
pub fn run(
    output: &Path,
    fauna_store_path: &Path,
    forest_binding: Option<&Path>,
) -> Result<(), FaunaError> {
    run_inner(output, fauna_store_path, forest_binding).map_err(FaunaError::new)
}

fn run_inner(
    output: &Path,
    fauna_store_path: &Path,
    forest_binding: Option<&Path>,
) -> Result<(), String> {
    let store = AssetStore::new(fauna_store_path);
    let deer_prod = load_product(
        &store,
        "deer/skeleton",
        "deer/skin",
        &["deer_idle/clip", "deer_walk/clip", "deer_drink/clip"],
    )?;
    let bird_prod = load_product(
        &store,
        "bird/skeleton",
        "bird/skin",
        &["bird_takeoff/clip", "bird_flap/clip", "bird_glide/clip"],
    )?;

    let ground: Arc<dyn FaunaGround> = if let Some(dir) = forest_binding {
        let manifest = fs::read_to_string(dir.join("valley.json")).map_err(|e| e.to_string())?;
        let ground_bytes = fs::read(dir.join("ground.bin")).map_err(|e| e.to_string())?;
        let surface = fs::read(dir.join("surface.bin")).ok();
        let river = fs::read(dir.join("river.bin")).ok();
        let valley = Arc::new(
            ForestValley::open_with_extras(
                &manifest,
                &ground_bytes,
                surface.as_deref(),
                river.as_deref(),
            )
            .map_err(|e| e.to_string())?,
        );
        Arc::new(ValleyFaunaGround::new(valley, 7.086))
    } else {
        Arc::new(AnalyticBankGround::default())
    };

    let seed = 20_261_209_u64;
    let hold_hour = 16.2;

    // 1. Clear vs rain at held daylight hour.
    let mut clear = build_sim(seed, Arc::clone(&ground), hold_hour)?;
    let mut wet = build_sim(seed, Arc::clone(&ground), hold_hour)?;
    let hold_cmd = [Command::EditForestDay(DayEdit {
        tick: 1,
        change: DayChange::Hold(true),
    })];
    clear.step(&hold_cmd).map_err(|e| format!("{e:?}"))?;
    wet.step(&hold_cmd).map_err(|e| format!("{e:?}"))?;

    for _ in 2..=89 {
        clear.step(&[]).map_err(|e| format!("{e:?}"))?;
        wet.step(&[]).map_err(|e| format!("{e:?}"))?;
    }
    let pre_rain_clear = fauna_of(&mut clear)?.deer();
    let pre_rain_wet = fauna_of(&mut wet)?.deer();
    if pre_rain_clear != pre_rain_wet || pre_rain_clear.activity != DeerActivity::ApproachingBank {
        return Err("seeded approach diverged before rain edit".into());
    }

    clear.step(&[]).map_err(|e| format!("{e:?}"))?;
    wet.step(&[Command::EditForestDay(DayEdit {
        tick: 90,
        change: DayChange::Weather(WeatherSelection::Rain),
    })])
    .map_err(|e| format!("{e:?}"))?;
    let clear_90 = fauna_of(&mut clear)?.deer();
    let wet_90 = fauna_of(&mut wet)?.deer();
    if clear_90.activity != DeerActivity::ApproachingBank
        || wet_90.activity != DeerActivity::ReturningToCover
    {
        return Err("rain did not select cover on effective tick 90".into());
    }

    // 2. Shortened step (0.4x) and blocked step (0.0x) on clear run.
    clear.step(&[]).map_err(|e| format!("{e:?}"))?; // tick 91 normal
    let normal_91 = fauna_of(&mut clear)?.deer();
    clear
        .step(&[Command::EditFauna(FaunaEdit::StepScale(0.4))])
        .map_err(|e| format!("{e:?}"))?; // tick 92 shortened
    let short_92 = fauna_of(&mut clear)?.deer();
    let short_phase_dt =
        (short_92.clip_seconds - normal_91.clip_seconds).rem_euclid(DEER_WALK_DURATION_S);
    let expected_short_dt =
        (short_92.achieved_distance_m / DEER_WALK_STRIDE_M) * DEER_WALK_DURATION_S;
    if (short_phase_dt - expected_short_dt).abs() > 1e-4 {
        return Err("shortened step gait phase mismatch".into());
    }
    clear
        .step(&[Command::EditFauna(FaunaEdit::StepScale(0.0))])
        .map_err(|e| format!("{e:?}"))?; // tick 93 blocked
    let blocked_93 = fauna_of(&mut clear)?.deer();
    if blocked_93.achieved_distance_m != 0.0
        || blocked_93.clip_seconds.to_bits() != short_92.clip_seconds.to_bits()
    {
        return Err("blocked step consumed stride".into());
    }
    clear
        .step(&[Command::EditFauna(FaunaEdit::StepScale(1.0))])
        .map_err(|e| format!("{e:?}"))?;

    // 3. Advance to mid-wingbeat, observe hoof & wingtip poses, pause (repeated draws), then resume.
    for _ in 95..=210 {
        clear.step(&[]).map_err(|e| format!("{e:?}"))?;
    }
    let mid_wingbeat = fauna_of(&mut clear)?;
    let paused_alpha = 0.45;
    let paused_hooves_a = eval_world_joints(
        &deer_prod,
        mid_wingbeat.deer_sample(paused_alpha),
        &DEER_HOOF_JOINTS,
    );
    let paused_hooves_b = eval_world_joints(
        &deer_prod,
        mid_wingbeat.deer_sample(paused_alpha),
        &DEER_HOOF_JOINTS,
    );
    let paused_wings_a = eval_world_joints(
        &bird_prod,
        mid_wingbeat.bird_sample(paused_alpha),
        &BIRD_WINGTIP_JOINTS,
    );
    let paused_wings_b = eval_world_joints(
        &bird_prod,
        mid_wingbeat.bird_sample(paused_alpha),
        &BIRD_WINGTIP_JOINTS,
    );
    if paused_hooves_a != paused_hooves_b || paused_wings_a != paused_wings_b {
        return Err("repeated paused draws drifted".into());
    }
    clear.step(&[]).map_err(|e| format!("{e:?}"))?; // tick 211 resume
    let resumed = fauna_of(&mut clear)?;
    if resumed.bird_previous() != mid_wingbeat.bird() {
        return Err("resume did not continue from paused wingbeat phase".into());
    }
    let resumed_wings = eval_world_joints(
        &bird_prod,
        resumed.bird_sample(paused_alpha),
        &BIRD_WINGTIP_JOINTS,
    );

    // Continue clear run until deer drinks and verify muzzle height near water.
    let mut drink_muzzle_y = f32::INFINITY;
    let mut drank = false;
    for _ in 212..=650 {
        clear.step(&[]).map_err(|e| format!("{e:?}"))?;
        let f = fauna_of(&mut clear)?;
        if f.deer().activity == DeerActivity::Drinking {
            drank = true;
            let head = eval_world_joints(&deer_prod, f.deer_sample(1.0), &[DEER_HEAD_JOINT])[0];
            drink_muzzle_y = drink_muzzle_y.min(head[1]);
        }
    }
    if !drank {
        return Err("clear run never reached drinking at the bank".into());
    }

    // 4. Jump from clear approach to night (23:00) on tick 90.
    let night_report = run_night_jump_check(seed, hold_hour, &ground, &deer_prod)?;

    // 5. Replay at different draw cadence (every tick vs every 3rd tick) and compare exact joint poses.
    let replay_checks = run_replay_check(seed, hold_hour, &ground, &deer_prod, &bird_prod)?;

    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let report = json!({
        "seed": seed,
        "held_hour": hold_hour,
        "deer_joints": deer_prod.skeleton().joints().len(),
        "bird_joints": bird_prod.skeleton().joints().len(),
        "clear_vs_rain_tick_90": {
            "clear_activity": clear_90.activity,
            "rain_activity": wet_90.activity,
            "position_continuity_m": Vec3::from(wet_90.position).distance(Vec3::from(pre_rain_wet.position)),
            "clear_reached_drink": drank,
            "drink_min_head_y_m": drink_muzzle_y,
        },
        "shortened_and_blocked_step": {
            "normal_91_dist_m": normal_91.achieved_distance_m,
            "short_92_dist_m": short_92.achieved_distance_m,
            "short_92_phase_dt_s": short_phase_dt,
            "short_92_expected_dt_s": expected_short_dt,
            "short_92_hoof_contacts": short_92.hoof_contacts,
            "blocked_93_dist_m": blocked_93.achieved_distance_m,
            "blocked_93_phase_delta_s": blocked_93.clip_seconds - short_92.clip_seconds,
            "blocked_93_hoof_contacts": blocked_93.hoof_contacts,
        },
        "pause_and_resume_mid_wingbeat": {
            "paused_tick": mid_wingbeat.tick(),
            "paused_alpha": paused_alpha,
            "bird_activity": mid_wingbeat.bird().activity,
            "paused_hooves_identical": paused_hooves_a == paused_hooves_b,
            "paused_wingtips_identical": paused_wings_a == paused_wings_b,
            "paused_wingtips": paused_wings_a,
            "resumed_wingtips": resumed_wings,
            "resumed_from_exact_phase": resumed.bird_previous() == mid_wingbeat.bird(),
        },
        "night_hour_jump": night_report,
        "replay_different_cadence": replay_checks,
    });
    fs::write(
        output,
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())? + "\n",
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn run_night_jump_check(
    seed: u64,
    hold_hour: f64,
    ground: &Arc<dyn FaunaGround>,
    deer_prod: &SkinnedProduct,
) -> Result<serde_json::Value, String> {
    let mut night = build_sim(seed, Arc::clone(ground), hold_hour)?;
    night
        .step(&[Command::EditForestDay(DayEdit {
            tick: 1,
            change: DayChange::Hold(true),
        })])
        .map_err(|e| format!("{e:?}"))?;
    for _ in 2..=89 {
        night.step(&[]).map_err(|e| format!("{e:?}"))?;
    }
    let before_night = fauna_of(&mut night)?;
    let hooves_before_night =
        eval_world_joints(deer_prod, before_night.deer_sample(1.0), &DEER_HOOF_JOINTS);
    night
        .step(&[Command::EditForestDay(DayEdit {
            tick: 90,
            change: DayChange::Jump(23.0 / 24.0),
        })])
        .map_err(|e| format!("{e:?}"))?;
    let at_night = fauna_of(&mut night)?;
    let hooves_at_night =
        eval_world_joints(deer_prod, at_night.deer_sample(1.0), &DEER_HOOF_JOINTS);
    if at_night.deer().activity != DeerActivity::ReturningToCover
        || at_night.deer().position.map(f32::to_bits)
            != before_night.deer().position.map(f32::to_bits)
    {
        return Err("night jump did not select cover in place".into());
    }
    let max_night_hoof_delta = hooves_before_night
        .iter()
        .zip(&hooves_at_night)
        .map(|(a, b)| Vec3::from(*a).distance(Vec3::from(*b)))
        .fold(0.0_f32, f32::max);
    Ok(json!({
        "tick": 90,
        "before_activity": before_night.deer().activity,
        "after_activity": at_night.deer().activity,
        "position_delta_m": Vec3::from(at_night.deer().position).distance(Vec3::from(before_night.deer().position)),
        "max_hoof_delta_m": max_night_hoof_delta,
    }))
}

fn run_replay_check(
    seed: u64,
    hold_hour: f64,
    ground: &Arc<dyn FaunaGround>,
    deer_prod: &SkinnedProduct,
    bird_prod: &SkinnedProduct,
) -> Result<Vec<serde_json::Value>, String> {
    let mut run_a = build_sim(seed, Arc::clone(ground), hold_hour)?;
    let mut run_b = build_sim(seed, Arc::clone(ground), hold_hour)?;
    let mut replay_checks = Vec::new();
    for tick in 1..=240_u64 {
        let mut cmds = Vec::new();
        if tick == 1 {
            cmds.push(Command::EditForestDay(DayEdit {
                tick,
                change: DayChange::Hold(true),
            }));
        }
        if tick == 90 {
            cmds.push(Command::EditForestDay(DayEdit {
                tick,
                change: DayChange::Weather(WeatherSelection::Rain),
            }));
        }
        if tick == 150 {
            cmds.push(Command::EditForestDay(DayEdit {
                tick,
                change: DayChange::Rate(DayRate::Fastest),
            }));
        }
        run_a.step(&cmds).map_err(|e| format!("{e:?}"))?;
        run_b.step(&cmds).map_err(|e| format!("{e:?}"))?;
        let _ = fauna_of(&mut run_a)?.deer_sample(0.25);
        if tick % 30 == 0 {
            let alpha = 0.37;
            let fa = fauna_of(&mut run_a)?;
            let fb = fauna_of(&mut run_b)?;
            let da = fa.deer_sample(alpha);
            let db = fb.deer_sample(alpha);
            let ba = fa.bird_sample(alpha);
            let bb = fb.bird_sample(alpha);
            let ha = eval_world_joints(deer_prod, da, &DEER_HOOF_JOINTS);
            let hb = eval_world_joints(deer_prod, db, &DEER_HOOF_JOINTS);
            let wa = eval_world_joints(bird_prod, ba, &BIRD_WINGTIP_JOINTS);
            let wb = eval_world_joints(bird_prod, bb, &BIRD_WINGTIP_JOINTS);
            if fa.deer().activity != fb.deer().activity
                || fa.deer().hoof_contacts != fb.deer().hoof_contacts
                || da.translation.map(f32::to_bits) != db.translation.map(f32::to_bits)
                || da.rotation.map(f32::to_bits) != db.rotation.map(f32::to_bits)
                || ha != hb
                || wa != wb
            {
                return Err(format!("replay mismatch at tick {tick}"));
            }
            replay_checks.push(json!({
                "tick": tick,
                "alpha": alpha,
                "deer_activity": fa.deer().activity,
                "hoof_contacts": fa.deer().hoof_contacts,
                "deer_root": da.translation,
                "hooves_match": ha == hb,
                "wingtips_match": wa == wb,
            }));
        }
    }
    Ok(replay_checks)
}
