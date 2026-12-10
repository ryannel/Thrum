//! WP2.3 submitted-pose witness on the real FOREST-ASSETS WP3 deer/bird and TERRAIN WP2 valley.
use std::{fs, path::Path, sync::Arc};

use glam::{Mat4, Vec3};
use thrum_asset_gpu::AnimationSample;
use thrum_render::contribution::EffectTime;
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
    AnalyticBankGround, BIRD_WINGTIP_JOINTS, DEER_CLIP_DRINK, DEER_CLIP_WALK, DEER_DRINK_MUZZLE,
    DEER_HEAD_JOINT, DEER_HOOF_JOINTS, DEER_HOOF_REST_XZ, DEER_JAW_JOINT, DEER_WALK_CYCLE_M,
    DEER_WALK_DURATION_S, DEER_WALK_STANCE_SWEEP_M, DeerActivity, FaunaEdit, FaunaError, FaunaFeed,
    FaunaGround, FaunaState, ValleyFaunaGround, deer_walk_stance,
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

/// World joint positions of a sample, posed exactly as the skinned draw poses it near the
/// camera (clip sampling, then limb reach through the placement transform).
fn world_pose(product: &SkinnedProduct, sample: &AnimationSample) -> (Vec<Vec3>, Vec<Mat4>) {
    let mut global = Vec::new();
    let mut palette = Vec::new();
    let model = sample.model(Mat4::IDENTITY);
    sample.pose(product, model, &mut global, &mut palette);
    let joints = global.iter().map(|m| (model * *m).w_axis.truncate()).collect();
    (joints, palette.iter().map(|m| model * *m).collect())
}

fn eval_world_joints(
    product: &SkinnedProduct,
    sample: AnimationSample,
    indices: &[usize],
) -> Vec<[f32; 3]> {
    let (joints, _) = world_pose(product, &sample);
    indices.iter().map(|&i| joints[i].to_array()).collect()
}

fn without_reach(mut sample: AnimationSample) -> AnimationSample {
    sample.reach = [None; thrum_asset_gpu::MAX_LIMB_REACHES];
    sample
}

fn time(tick: u64, alpha: f32) -> EffectTime {
    EffectTime {
        epoch: 1,
        timeline: 0,
        tick,
        tick_duration: std::time::Duration::from_secs_f64(1.0 / 60.0),
        alpha,
        display_phase: alpha,
        capture: false,
    }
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

fn step(sim: &mut Simulation, commands: &[Command]) -> Result<(), String> {
    sim.step(commands).map(|_| ()).map_err(|e| format!("{e:?}"))
}

fn held_hour(tick: u64) -> Vec<Command> {
    if tick == 1 {
        vec![Command::EditForestDay(DayEdit {
            tick,
            change: DayChange::Hold(true),
        })]
    } else {
        Vec::new()
    }
}

#[derive(Default)]
struct Spread(Vec<f32>);

impl Spread {
    fn push(&mut self, value: f32) {
        self.0.push(value);
    }

    fn summary(&self) -> serde_json::Value {
        let mut v = self.0.clone();
        v.sort_by(f32::total_cmp);
        let at = |q: f32| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss,
                reason = "percentile index"
            )]
            let i = ((v.len().max(1) - 1) as f32 * q).round() as usize;
            v.get(i).copied().unwrap_or(0.0)
        };
        json!({ "count": v.len(), "median": at(0.5), "p95": at(0.95), "max": at(1.0) })
    }

    fn max(&self) -> f32 {
        self.0.iter().copied().fold(0.0, f32::max)
    }
}

/// Vertices whose strongest influence is the head or jaw: the muzzle is their lowest point.
fn head_vertices(product: &SkinnedProduct) -> Vec<usize> {
    product
        .skin()
        .vertices()
        .iter()
        .enumerate()
        .filter(|(_, v)| {
            let strongest = (0..4)
                .max_by(|&a, &b| v.weights[a].total_cmp(&v.weights[b]))
                .map_or(0, |s| v.joints[s] as usize);
            strongest == DEER_HEAD_JOINT || strongest == DEER_JAW_JOINT
        })
        .map(|(i, _)| i)
        .collect()
}

fn lowest_vertex(product: &SkinnedProduct, palette: &[Mat4], vertices: &[usize]) -> Vec3 {
    let all = product.skin().vertices();
    vertices
        .iter()
        .map(|&i| {
            let v = all[i];
            (0..4).fold(Vec3::ZERO, |acc, s| {
                acc + v.weights[s]
                    * palette[v.joints[s] as usize].transform_point3(Vec3::from(v.position))
            })
        })
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap_or(Vec3::splat(f32::INFINITY))
}

/// The committed gait, hoof, head and wingtip constants against the cooked clips.
fn gait_against_clip(deer: &SkinnedProduct, bird: &SkinnedProduct) -> Result<serde_json::Value, String> {
    let (mut global, mut palette) = (Vec::new(), Vec::new());
    deer.sample_clip_from_rest(0, 0.0, true, 0.0, &mut global, &mut palette);
    for (hoof, &joint) in DEER_HOOF_JOINTS.iter().enumerate() {
        let p = global[joint].w_axis.truncate();
        let [x, z] = DEER_HOOF_REST_XZ[hoof];
        if p.y.abs() > 0.002 || (p.x - x).abs() > 0.002 || (p.z - z).abs() > 0.002 {
            return Err(format!("rest hoof {hoof} (joint {joint}) at {p:?}, not on ground at [{x}, {z}]"));
        }
    }
    if deer.skeleton().joints()[DEER_JAW_JOINT].parent as usize != DEER_HEAD_JOINT {
        return Err("jaw joint is not the head's child".into());
    }
    let mut stance_mismatch = 0;
    let mut x_err = 0.0_f32;
    let mut sweep_per_frame = Spread::default();
    let mut previous: Option<Vec<Vec3>> = None;
    for frame in 0..84 {
        #[expect(clippy::cast_precision_loss, reason = "frame index")]
        let seconds = frame as f32 / 60.0;
        deer.sample_clip_from_rest(DEER_CLIP_WALK, seconds, true, 1.0, &mut global, &mut palette);
        let hooves: Vec<Vec3> = DEER_HOOF_JOINTS.iter().map(|&j| global[j].w_axis.truncate()).collect();
        let stance = deer_walk_stance(seconds);
        for hoof in 0..4 {
            let grounded = hooves[hoof].y < 0.001;
            if grounded != stance[hoof].is_some() {
                stance_mismatch += 1;
            }
            if let Some(fraction) = stance[hoof] {
                let want = DEER_HOOF_REST_XZ[hoof][0] + DEER_WALK_STANCE_SWEEP_M * (0.5 - fraction);
                x_err = x_err.max((hooves[hoof].x - want).abs());
                if let Some(prev) = &previous
                    && prev[hoof].y < 0.001
                    && grounded
                {
                    sweep_per_frame.push(prev[hoof].x - hooves[hoof].x);
                }
            }
        }
        previous = Some(hooves);
    }
    let median_sweep = sweep_per_frame.summary()["median"].as_f64().unwrap_or(0.0);
    #[expect(clippy::cast_possible_truncation, reason = "metres")]
    let measured_cycle = (median_sweep * 84.0) as f32;
    if stance_mismatch != 0 || x_err > 0.002 || (measured_cycle / DEER_WALK_CYCLE_M - 1.0).abs() > 0.01 {
        return Err(format!(
            "walk gait differs from the clip: {stance_mismatch} stance frames, x error {x_err}, cycle {measured_cycle}"
        ));
    }
    let head = head_vertices(deer);
    let mut muzzle = Vec3::splat(f32::INFINITY);
    for frame in 0..265 {
        #[expect(clippy::cast_precision_loss, reason = "frame index")]
        let seconds = frame as f32 / 60.0;
        deer.sample_clip_from_rest(DEER_CLIP_DRINK, seconds, false, 1.0, &mut global, &mut palette);
        let low = lowest_vertex(deer, &palette, &head);
        if low.y < muzzle.y {
            muzzle = low;
        }
    }
    if muzzle.distance(Vec3::from(DEER_DRINK_MUZZLE)) > 0.006 {
        return Err(format!("drink muzzle {muzzle:?} differs from {DEER_DRINK_MUZZLE:?}"));
    }
    bird.sample_clip_from_rest(2, 0.0, true, 1.0, &mut global, &mut palette);
    let widest: Vec<usize> = {
        let mut order: Vec<usize> = (0..global.len()).collect();
        order.sort_by(|&a, &b| global[b].w_axis.z.abs().total_cmp(&global[a].w_axis.z.abs()));
        let mut two = vec![order[0], order[1]];
        two.sort_unstable();
        two
    };
    if widest != BIRD_WINGTIP_JOINTS {
        return Err(format!("bird wingtips are joints {widest:?}"));
    }
    Ok(json!({
        "walk_frames": 84,
        "stance_window_mismatches": stance_mismatch,
        "stance_x_max_error_m": x_err,
        "stance_sweep_per_frame_m": sweep_per_frame.summary(),
        "measured_cycle_m": measured_cycle,
        "committed_cycle_m": DEER_WALK_CYCLE_M,
        "drink_lowest_muzzle_model_m": muzzle.to_array(),
        "glide_wingtip_joints": widest,
        "glide_wingtip_z_m": [global[BIRD_WINGTIP_JOINTS[0]].w_axis.z, global[BIRD_WINGTIP_JOINTS[1]].w_axis.z],
    }))
}

/// Visit at the held hour, drawn through the feed each tick: per-hoof slip while held, hoof
/// clearance above the ground under it, and the drinking muzzle against the river surface.
#[expect(clippy::too_many_lines, reason = "one measured visit with its segments")]
fn visit_footing(
    seed: u64,
    hold_hour: f64,
    ground: &Arc<dyn FaunaGround>,
    deer: &SkinnedProduct,
) -> Result<serde_json::Value, String> {
    let mut sim = build_sim(seed, Arc::clone(ground), hold_hour)?;
    let feed = FaunaFeed::new();
    let head = head_vertices(deer);
    let mut held_slip = [Spread::default(), Spread::default(), Spread::default()];
    let mut fk_slip = [Spread::default(), Spread::default(), Spread::default()];
    let mut ramp_slip = Spread::default();
    let mut clearance = [Spread::default(), Spread::default()];
    let mut fk_clearance = Spread::default();
    let mut muzzle_gap = Spread::default();
    let mut muzzle_dry = 0;
    let mut previous: Option<(Arc<FaunaState>, Vec<Vec3>, Vec<Vec3>)> = None;
    let mut activities: Vec<(u64, DeerActivity)> = Vec::new();
    for tick in 1..=1100_u64 {
        let mut commands = held_hour(tick);
        match tick {
            100 => commands.push(Command::EditFauna(FaunaEdit::StepScale(0.4))),
            150 => commands.push(Command::EditFauna(FaunaEdit::StepScale(0.0))),
            165 => commands.push(Command::EditFauna(FaunaEdit::StepScale(1.0))),
            _ => {}
        }
        step(&mut sim, &commands)?;
        let state = fauna_of(&mut sim)?;
        feed.publish(Arc::clone(&state));
        let d = state.deer();
        if activities.last().is_none_or(|(_, a)| *a != d.activity) {
            activities.push((tick, d.activity));
        }
        let sample = feed.deer_sample(time(tick, 1.0));
        let (joints, palette) = world_pose(deer, &sample);
        let (fk_joints, _) = world_pose(deer, &without_reach(sample));
        let hooves: Vec<Vec3> = DEER_HOOF_JOINTS.iter().map(|&j| joints[j]).collect();
        let fk: Vec<Vec3> = DEER_HOOF_JOINTS.iter().map(|&j| fk_joints[j]).collect();
        let segment = match tick {
            100..150 => 1,
            150..165 => 2,
            _ => 0,
        };
        let walking = d.clip_index == DEER_CLIP_WALK && d.blend_from.is_none();
        for hoof in 0..4 {
            if d.hoof_contacts[hoof] {
                let under = ground.ground_sample(hooves[hoof].x, hooves[hoof].z).0;
                clearance[usize::from(!walking)].push((hooves[hoof].y - under).abs());
                if !walking && (hooves[hoof].y - under).abs() > 0.008 { eprintln!("DBGSTAND tick {tick} hoof {hoof} gap {:.3} act {:?} clip {} blend {:.2} from {:?}", hooves[hoof].y - under, d.activity, d.clip_index, d.blend, d.blend_from.map(|f| f.clip_index)); }
                let fk_under = ground.ground_sample(fk[hoof].x, fk[hoof].z).0;
                fk_clearance.push((fk[hoof].y - fk_under).abs());
            }
            if let Some((p, ph, pfk)) = &previous {
                let pd = p.deer();
                let same_hold = walking
                    && pd.hoof_contacts[hoof]
                    && d.hoof_contacts[hoof]
                    && pd.hoof_pins[hoof] == d.hoof_pins[hoof];
                if !same_hold {
                    continue;
                }
                let slip = (hooves[hoof] - ph[hoof]).with_y(0.0).length();
                let fk_step = (fk[hoof] - pfk[hoof]).with_y(0.0).length();
                if pd.pin_weights[hoof] >= 0.999 && d.pin_weights[hoof] >= 0.999 {
                    if slip > 0.001 { eprintln!("DBG slip tick {tick} hoof {hoof} slip {slip:.4} act {:?} pos {:?} yaw {:.3} pin {:?} hoof {:?} fk {:?} gap {:.3}", d.activity, d.position, d.yaw, d.hoof_pins[hoof], hooves[hoof], fk[hoof], hooves[hoof].y - ground.ground_sample(hooves[hoof].x, hooves[hoof].z).0); }
                    held_slip[segment].push(slip);
                    fk_slip[segment].push(fk_step);
                } else {
                    if slip > 0.01 { eprintln!("DBGRAMP tick {tick} hoof {hoof} slip {slip:.3} w {:.3}->{:.3} act {:?} blend {:.2} from {:?}", pd.pin_weights[hoof], d.pin_weights[hoof], d.activity, d.blend, d.blend_from.map(|f| f.clip_index)); }
                    ramp_slip.push(slip);
                }
            }
        }
        if d.activity == DeerActivity::Drinking && d.blend_from.is_none() {
            let tip = lowest_vertex(deer, &palette, &head);
            match ground.water_level(tip.x, tip.z) {
                Some(water) => { muzzle_gap.push(tip.y - water); if tick % 40 == 0 { eprintln!("DBGMUZ tick {tick} tip {tip:?} water {water} root {:?} pitch {:.3} yaw {:.3} bank {:?} clip {:.2}", d.position, d.pitch, d.yaw, state.bank_waypoint(), d.clip_seconds); } }
                None => muzzle_dry += 1,
            }
        }
        previous = Some((state, hooves, fk));
    }
    let drank = activities.iter().any(|(_, a)| *a == DeerActivity::Drinking);
    let left = activities
        .iter()
        .skip_while(|(_, a)| *a != DeerActivity::Drinking)
        .any(|(_, a)| *a == DeerActivity::ReturningToCover);
    let lowest_gap = muzzle_gap.0.iter().copied().fold(f32::INFINITY, f32::min);
    let failures: Vec<String> = [
        (!drank || !left).then(|| "visit did not drink and leave".to_owned()),
        (held_slip.iter().map(Spread::max).fold(0.0, f32::max) > 0.0005)
            .then(|| "held hoof slipped".to_owned()),
        (clearance[0].max() > 0.01).then(|| "walking stance hoof off the ground".to_owned()),
        (clearance[1].max() > 0.01).then(|| "standing hoof off the ground".to_owned()),
        (!(-0.04..=0.005).contains(&lowest_gap) || muzzle_dry > 0)
            .then(|| format!("muzzle gap {lowest_gap}, {muzzle_dry} dry drink ticks")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let report = json!({
        "ticks": 1100,
        "activities": activities.iter().map(|(t, a)| json!({"tick": t, "activity": a})).collect::<Vec<_>>(),
        "held_hoof_slip_per_tick_m": {
            "normal_step": held_slip[0].summary(),
            "shortened_0_4_step_ticks_100_149": held_slip[1].summary(),
            "blocked_step_ticks_150_164": held_slip[2].summary(),
        },
        "same_hooves_clip_only_slip_per_tick_m": {
            "normal_step": fk_slip[0].summary(),
            "shortened_0_4_step": fk_slip[1].summary(),
            "blocked_step": fk_slip[2].summary(),
        },
        "stance_ramp_slip_per_tick_m": ramp_slip.summary(),
        "stance_hoof_ground_gap_m": {
            "walking": clearance[0].summary(),
            "standing_idle_and_drink": clearance[1].summary(),
            "clip_only_all_contacts": fk_clearance.summary(),
        },
        "drink_muzzle_minus_water_m": muzzle_gap.summary(),
        "drink_lowest_muzzle_minus_water_m": lowest_gap,
        "drink_ticks_muzzle_over_dry_ground": muzzle_dry,
    });
    if !failures.is_empty() {
        return Err(format!("visit footing: {}\n{report:#}", failures.join("; ")));
    }
    Ok(report)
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

#[expect(clippy::too_many_lines, reason = "the WP2.3 sequence in order")]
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

    let gait = gait_against_clip(&deer_prod, &bird_prod)?;
    let footing = visit_footing(seed, hold_hour, &ground, &deer_prod)?;

    // Clear vs rain at the held daylight hour.
    let mut clear = build_sim(seed, Arc::clone(&ground), hold_hour)?;
    let mut wet = build_sim(seed, Arc::clone(&ground), hold_hour)?;
    for tick in 1..=89 {
        step(&mut clear, &held_hour(tick))?;
        step(&mut wet, &held_hour(tick))?;
    }
    let pre_rain_clear = fauna_of(&mut clear)?.deer();
    let pre_rain_wet = fauna_of(&mut wet)?.deer();
    if pre_rain_clear != pre_rain_wet || pre_rain_clear.activity != DeerActivity::ApproachingBank {
        return Err("seeded approach diverged before rain edit".into());
    }
    step(&mut clear, &[])?;
    step(
        &mut wet,
        &[Command::EditForestDay(DayEdit {
            tick: 90,
            change: DayChange::Weather(WeatherSelection::Rain),
        })],
    )?;
    let clear_90 = fauna_of(&mut clear)?.deer();
    let wet_90 = fauna_of(&mut wet)?.deer();
    if clear_90.activity != DeerActivity::ApproachingBank
        || wet_90.activity != DeerActivity::ReturningToCover
    {
        return Err("rain did not select cover on effective tick 90".into());
    }

    // Shortened and blocked steps: phase follows achieved distance over the cycle length.
    step(&mut clear, &[])?;
    let normal_91 = fauna_of(&mut clear)?.deer();
    step(&mut clear, &[Command::EditFauna(FaunaEdit::StepScale(0.4))])?;
    let short_92 = fauna_of(&mut clear)?.deer();
    let short_phase_dt =
        (short_92.clip_seconds - normal_91.clip_seconds).rem_euclid(DEER_WALK_DURATION_S);
    let expected_short_dt = (short_92.achieved_distance_m / DEER_WALK_CYCLE_M) * DEER_WALK_DURATION_S;
    if (short_phase_dt - expected_short_dt).abs() > 1e-4 {
        return Err("shortened step gait phase mismatch".into());
    }
    step(&mut clear, &[Command::EditFauna(FaunaEdit::StepScale(0.0))])?;
    let blocked_93 = fauna_of(&mut clear)?.deer();
    if blocked_93.achieved_distance_m != 0.0
        || blocked_93.clip_seconds.to_bits() != short_92.clip_seconds.to_bits()
        || blocked_93.hoof_pins != short_92.hoof_pins
    {
        return Err("blocked step consumed stride or moved a held hoof".into());
    }
    step(&mut clear, &[Command::EditFauna(FaunaEdit::StepScale(1.0))])?;

    // Pause mid-wingbeat in the drawn path, with the world publishing a tick ahead.
    let feed = FaunaFeed::new();
    let mut tick = 94;
    loop {
        step(&mut clear, &[])?;
        let state = fauna_of(&mut clear)?;
        feed.publish(Arc::clone(&state));
        let bird = state.bird();
        if tick >= 200 && bird.activity == super::BirdActivity::Flapping && bird.blend_from.is_none() {
            let phase = bird.clip_seconds / super::BIRD_FLAP_DURATION_S;
            if (0.3..0.7).contains(&phase) {
                break;
            }
        }
        tick += 1;
        if tick > 2000 {
            return Err("bird never reached mid-wingbeat".into());
        }
    }
    let paused = fauna_of(&mut clear)?;
    let paused_tick = paused.tick();
    let paused_alpha = 0.45;
    let draw = |feed: &FaunaFeed, t: u64, a: f32| {
        let (deer_joints, deer_palette) = world_pose(&deer_prod, &feed.deer_sample(time(t, a)));
        let (bird_joints, bird_palette) = world_pose(&bird_prod, &feed.bird_sample(time(t, a)));
        (deer_joints, deer_palette, bird_joints, bird_palette)
    };
    let held: Vec<_> = (0..5).map(|_| draw(&feed, paused_tick, paused_alpha)).collect();
    let pause_holds = held.windows(2).all(|w| w[0] == w[1]);
    // The world commits and publishes the next tick before the renderer presents it.
    step(&mut clear, &[])?;
    let ahead = fauna_of(&mut clear)?;
    feed.publish(Arc::clone(&ahead));
    let with_world_ahead = draw(&feed, paused_tick, paused_alpha);
    let ahead_ignored = with_world_ahead == held[0];
    let newest_differs = {
        let (bird_joints, ..) = world_pose(&bird_prod, &ahead.bird_sample(paused_alpha));
        bird_joints != held[0].2
    };
    let end_of_paused = draw(&feed, paused_tick, 1.0);
    let start_of_resumed = draw(&feed, paused_tick + 1, 0.0);
    // Presentation at the end of the paused tick and the start of the next one is the same
    // committed endpoint, evaluated from either side.
    let resume_gap_m = end_of_paused
        .0
        .iter()
        .zip(&start_of_resumed.0)
        .chain(end_of_paused.2.iter().zip(&start_of_resumed.2))
        .map(|(a, b)| a.distance(*b))
        .fold(0.0_f32, f32::max);
    let resume_continuous = resume_gap_m < 1e-4;
    let resumed_from_phase = ahead.bird_previous() == paused.bird();
    let wing = |d: &(Vec<Vec3>, Vec<Mat4>, Vec<Vec3>, Vec<Mat4>)| {
        BIRD_WINGTIP_JOINTS.map(|j| d.2[j].to_array())
    };
    if !(pause_holds && ahead_ignored && resume_continuous && resumed_from_phase) {
        return Err(format!(
            "pause: holds {pause_holds}, world-ahead ignored {ahead_ignored}, resume gap {resume_gap_m}, phase {resumed_from_phase}"
        ));
    }

    let night_report = run_night_jump_check(seed, hold_hour, &ground, &deer_prod)?;
    let replay_checks = run_replay_check(seed, hold_hour, &ground, &deer_prod, &bird_prod)?;

    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let report = json!({
        "seed": seed,
        "held_hour": hold_hour,
        "deer_joints": deer_prod.skeleton().joints().len(),
        "bird_joints": bird_prod.skeleton().joints().len(),
        "joints": {
            "deer_hooves_bl_br_fl_fr": DEER_HOOF_JOINTS,
            "deer_head": DEER_HEAD_JOINT,
            "deer_jaw": DEER_JAW_JOINT,
            "bird_wingtips": BIRD_WINGTIP_JOINTS,
        },
        "gait_against_cooked_clip": gait,
        "visit_footing_drawn": footing,
        "clear_vs_rain_tick_90": {
            "clear_activity": clear_90.activity,
            "rain_activity": wet_90.activity,
            "position_continuity_m": Vec3::from(wet_90.position).distance(Vec3::from(pre_rain_wet.position)),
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
            "blocked_93_held_points_unchanged": blocked_93.hoof_pins == short_92.hoof_pins,
        },
        "pause_and_resume_mid_wingbeat_drawn": {
            "paused_tick": paused_tick,
            "paused_alpha": paused_alpha,
            "flap_phase": paused.bird().clip_seconds / super::BIRD_FLAP_DURATION_S,
            "repeated_draws_identical": pause_holds,
            "world_published_tick_ahead": ahead.tick(),
            "draw_ignores_tick_ahead": ahead_ignored,
            "newest_state_would_differ": newest_differs,
            "paused_wingtips": wing(&held[0]),
            "resume_continuous_at_tick_boundary": resume_continuous,
            "resume_boundary_max_joint_gap_m": resume_gap_m,
            "resumed_from_exact_phase": resumed_from_phase,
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
    for tick in 1..=89 {
        step(&mut night, &held_hour(tick))?;
    }
    let before_night = fauna_of(&mut night)?;
    let hooves_before_night =
        eval_world_joints(deer_prod, before_night.deer_sample(1.0), &DEER_HOOF_JOINTS);
    step(
        &mut night,
        &[Command::EditForestDay(DayEdit {
            tick: 90,
            change: DayChange::Jump(23.0 / 24.0),
        })],
    )?;
    let at_night = fauna_of(&mut night)?;
    let hooves_at_night =
        eval_world_joints(deer_prod, at_night.deer_sample(1.0), &DEER_HOOF_JOINTS);
    if at_night.deer().activity != DeerActivity::ReturningToCover
        || [at_night.deer().position[0], at_night.deer().position[2]].map(f32::to_bits)
            != [before_night.deer().position[0], before_night.deer().position[2]].map(f32::to_bits)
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

/// Replay the same seed and effective-tick edits with two draw cadences: one presents every
/// tick as it is published, the other lets the world publish three ticks ahead and then
/// presents them. Every drawn palette must match at the same tick and presentation fraction.
fn run_replay_check(
    seed: u64,
    hold_hour: f64,
    ground: &Arc<dyn FaunaGround>,
    deer_prod: &SkinnedProduct,
    bird_prod: &SkinnedProduct,
) -> Result<serde_json::Value, String> {
    let commands = |tick: u64| {
        let mut cmds = held_hour(tick);
        match tick {
            60 => cmds.push(Command::EditFauna(FaunaEdit::StepScale(0.4))),
            70 => cmds.push(Command::EditFauna(FaunaEdit::StepScale(1.0))),
            90 => cmds.push(Command::EditForestDay(DayEdit {
                tick,
                change: DayChange::Weather(WeatherSelection::Rain),
            })),
            150 => cmds.push(Command::EditForestDay(DayEdit {
                tick,
                change: DayChange::Rate(DayRate::Fastest),
            })),
            _ => {}
        }
        cmds
    };
    let alphas = [0.0_f32, 0.37, 0.81];
    let mut run_a = build_sim(seed, Arc::clone(ground), hold_hour)?;
    let feed_a = FaunaFeed::new();
    let mut drawn_a = Vec::new();
    for tick in 1..=300_u64 {
        step(&mut run_a, &commands(tick))?;
        feed_a.publish(fauna_of(&mut run_a)?);
        for &a in &alphas {
            drawn_a.push((
                world_pose(deer_prod, &feed_a.deer_sample(time(tick, a))).1,
                world_pose(bird_prod, &feed_a.bird_sample(time(tick, a))).1,
            ));
        }
    }
    let mut run_b = build_sim(seed, Arc::clone(ground), hold_hour)?;
    let feed_b = FaunaFeed::new();
    let mut compared = 0;
    let mut mismatches = Vec::new();
    for burst in 0..100_u64 {
        for k in 1..=3 {
            let tick = burst * 3 + k;
            step(&mut run_b, &commands(tick))?;
            feed_b.publish(fauna_of(&mut run_b)?);
        }
        for k in 1..=3 {
            let tick = burst * 3 + k;
            for (i, &a) in alphas.iter().enumerate() {
                let b = (
                    world_pose(deer_prod, &feed_b.deer_sample(time(tick, a))).1,
                    world_pose(bird_prod, &feed_b.bird_sample(time(tick, a))).1,
                );
                #[expect(clippy::cast_possible_truncation, reason = "tick within run")]
                let index = (tick as usize - 1) * alphas.len() + i;
                compared += 1;
                if drawn_a[index] != b {
                    mismatches.push(json!({"tick": tick, "alpha": a}));
                }
            }
        }
    }
    if !mismatches.is_empty() {
        return Err(format!("replay draws differ at {mismatches:?}"));
    }
    Ok(json!({
        "ticks": 300,
        "alphas": alphas,
        "cadence_a": "present each tick as published",
        "cadence_b": "world publishes three ticks ahead, then presents them",
        "drawn_palettes_compared": compared,
        "palette_mismatches": 0,
    }))
}
