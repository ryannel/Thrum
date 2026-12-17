//! Cross-target, bit-for-bit conformance for the reference herd and flock, crowd and bank, and
//! the bank's record of why each animal chose what it did.

use serde_json::json;

/// Run the recorded herd and flock and return per-tick world digests and witness counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn herd(straight: bool, parallel: bool) -> String {
    let result = herd_3d::run(straight, parallel);
    let timeline: Vec<String> = result
        .timeline
        .iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    let group = |i: usize, members: u32| {
        let [neighbours, boxes, pairs] = result.work[i];
        json!({"members": members, "terms": result.terms[i], "neighbours": neighbours,
               "boxes_examined": boxes, "pair_tests": pairs})
    };
    json!({
        "timeline": timeline,
        "route_corners": result.route_corners,
        "route_length": result.route_length,
        "spread_bits": format!("{:08x}", result.spread.to_bits()),
        "spread_within": result.spread <= thrum_core::profile::Number::from_i32(herd_3d::SPREAD),
        "spread_limit": herd_3d::SPREAD,
        "below_ground": result.below_ground,
        "below_floor_over_ridge": result.below_floor_over_ridge,
        "over_ridge": result.over_ridge,
        "changed_rewinds": result.changed_rewinds,
        "stepped": result.stepped,
        "one_query_each": result.one_query_each,
        "herd": group(0, herd_3d::HERD),
        "flock": group(1, herd_3d::FLOCK),
        "parallel_jobs": result.parallel_jobs,
        "lowest_clearance": result
            .lowest
            .iter()
            .map(|(height, _)| f32::from_bits(height.to_bits()))
            .fold(f32::INFINITY, f32::min),
    })
    .to_string()
}

/// Run the recorded crowd and return per-tick world digests and witness counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn crowd(straight: bool, parallel: bool) -> String {
    let result = herd_3d::run_crowd(straight, parallel);
    let timeline: Vec<String> = result
        .timeline
        .iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    let float = |value: thrum_core::profile::Number| f32::from_bits(value.to_bits());
    json!({
        "timeline": timeline,
        "overlaps": result.overlaps,
        "closest": float(result.closest),
        "wall_breaches": result.wall_breaches,
        "wall_closest": float(result.wall_closest),
        "beyond": result.beyond,
        "members": result.members,
        "all_beyond_at": result.all_beyond_at,
        "first_overlap": result.first_overlap.map(|(tick, pair, gap)| json!([tick, pair, float(gap)])),
        "changed_rewinds": result.changed_rewinds,
        "stepped": result.stepped,
        "one_query_each": result.one_query_each,
        "neighbours": result.work[0],
        "edges": result.work[1],
        "steps": result.work[2],
        "slip": float(result.slip),
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}

/// Run the recorded bank and return per-tick world digests and witness counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn bank(straight: bool, parallel: bool) -> String {
    let result = herd_3d::run_bank(straight, parallel, None);
    let timeline: Vec<String> = result
        .timeline
        .iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    json!({
        "timeline": timeline,
        "deer": herd_3d::DEER,
        "birds": herd_3d::BIRDS,
        "crowded_ticks": result.crowded_ticks,
        "refused": result.refused,
        "drank": result.drank,
        "perched": result.perched,
        "told_closed": result.told_closed,
        "chose_after_closed": result.chose_after_closed,
        "claimed_target": result.claimed_target,
        "done_inside_stay": result.done_inside_stay,
        "kept_by_bonus": result.kept_by_bonus,
        "held_by_stay": result.held_by_stay,
        "changed_on_event": result.changed_on_event,
        "pushed": result.pushed,
        "dropped_claims": result.dropped_claims,
        "changed_rewinds": result.changed_rewinds,
        "stepped": result.stepped,
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}

/// Run the recorded visit and return per-tick world digests and witness counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn visit(straight: bool, parallel: bool) -> String {
    let result = herd_3d::run_visit(straight, parallel, None);
    let timeline: Vec<String> = result
        .timeline
        .iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    json!({
        "timeline": timeline,
        "deer": herd_3d::VISIT_DEER,
        "crowded_ticks": result.crowded_ticks,
        "unheld_drink_ticks": result.unheld_drink_ticks,
        "leaked_spot_ticks": result.leaked_spot_ticks,
        "interrupted_walking": result.interrupted_walking,
        "interrupted_drinking": result.interrupted_drinking,
        "completed_drinks": result.completed_drinks,
        "guard_timed_out": result.guard_timed_out,
        "changed_rewinds": result.changed_rewinds,
        "stepped": result.stepped,
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}

/// Run the recorded errand and return per-tick world digests and witness counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn errand(straight: bool, parallel: bool) -> String {
    let result = herd_3d::run_errand(straight, parallel, None);
    let timeline: Vec<String> = result
        .timeline
        .iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    json!({
        "timeline": timeline,
        "porters": herd_3d::ERRAND_PORTERS,
        "two_carrier_ticks": result.two_carrier_ticks,
        "missing_load_ticks": result.missing_load_ticks,
        "intent_for_game_moved_ticks": result.intent_for_game_moved_ticks,
        "porter1_interrupted_carrying": result.porter_flags.porter1_interrupted_carrying,
        "porter1_held_after_interrupt_ticks": result.porter1_held_after_interrupt_ticks,
        "porter0_interrupted_on_crossing": result.porter_flags.porter0_interrupted_on_crossing,
        "porter0_finished_crossing_before_flee": result.porter_flags.porter0_finished_crossing_before_flee,
        "despawned_porter_load_exists": result.despawned_porter_load_exists,
        "watchman_held_across_two_routines": result.watchman_held_across_two_routines,
        "watchman_lost_spot_ticks": result.watchman_lost_spot_ticks,
        "animal_exit_ticks": result.animal_exit_ticks,
        "animal_moved_during_exit_ticks": result.animal_moved_during_exit_ticks,
        "overlay_glanced_while_main_ran": result.overlay_glanced_while_main_ran,
        "main_ended_by_overlay": result.main_ended_by_overlay,
        "default_crossing_ticks": result.default_crossing_ticks,
        "gate_opened_events": result.gate_opened_events,
        "changed_rewinds": result.changed_rewinds,
        "stepped": result.stepped,
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}

/// The record of why an animal of the recorded bank chose what it did, as lines of text: its
/// last scoring at or before a tick, or its last scoring of the trace. The first animal when
/// none is named.
///
/// # Panics
/// If the runtime refuses the trace, or the animal does not exist or never scored by the tick.
pub fn why(character: Option<u32>, tick: Option<u64>) -> String {
    let character = character.unwrap_or(0);
    assert!(
        character < herd_3d::DEER + herd_3d::BIRDS,
        "the bank has animals 0 to {}",
        herd_3d::DEER + herd_3d::BIRDS - 1
    );
    let result = herd_3d::run_bank(false, false, Some(character));
    let record = result
        .whys
        .iter()
        .rev()
        .find(|why| tick.is_none_or(|tick| why.tick <= tick))
        .expect("the animal scored by then");
    let names = herd_3d::names(character < herd_3d::DEER);
    let mut text = record.lines(&names).join("\n");
    text.push('\n');
    text
}

/// Run the recorded watch and return per-tick world digests and witness counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn watch(straight: bool, parallel: bool) -> String {
    let result = herd_3d::run_watch(straight, parallel);
    let timeline: Vec<String> = result
        .timeline
        .iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    json!({
        "timeline": timeline,
        "herd": result.herd,
        "ray_allowance": result.ray_allowance,
        "max_rays_cast": result.max_rays_cast,
        "sight_formed": result.sight_formed,
        "hearing_formed": result.hearing_formed,
        "proximity_formed": result.proximity_formed,
        "rays_blocked": result.rays_blocked,
        "ticks_with_deferred_rays": result.ticks_with_deferred_rays,
        "renewed": result.renewed,
        "forgotten": result.forgotten,
        "alarm_ticks": result.alarm_ticks,
        "returned_after_alarm": result.returned_after_alarm,
        "dropped_percepts": result.dropped_percepts,
        "changed_rewinds": result.changed_rewinds,
        "stepped": result.stepped,
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}

/// Run the recorded chase and return per-tick world digests and witness counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn chase(straight: bool, parallel: bool) -> String {
    let result = herd_3d::run_chase(straight, parallel);
    let timeline: Vec<String> = result
        .timeline
        .iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    json!({
        "timeline": timeline,
        "guards": result.guards,
        "lost_steps": result.lost_steps,
        "search_from_last_known": result.search_from_last_known,
        "set_out_for_told": result.set_out_for_told,
        "set_out_for_place": result.set_out_for_place,
        "told_refused": result.told_refused,
        "wrong_steering_target_ticks": result.wrong_steering_target_ticks,
        "changed_rewinds": result.changed_rewinds,
        "stepped": result.stepped,
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}

/// Run the recorded range and return per-tick world digests and witness counts.
///
/// # Panics
/// If the runtime refuses the trace or its history.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]
pub fn range(straight: bool, parallel: bool) -> String {
    let result = herd_3d::run_range(straight, parallel);
    let timeline: Vec<String> = result
        .timeline
        .iter()
        .map(|digest| format!("{digest:016x}"))
        .collect();
    json!({
        "timeline": timeline,
        "characters": result.characters,
        "tier_character_ticks": result.tier_character_ticks,
        "moved_nearer": result.moved_nearer,
        "moved_farther": result.moved_farther,
        "woken_by_poi": result.woken_by_poi,
        "woken_at_itinerary_mismatch": result.woken_at_itinerary_mismatch,
        "woken_checked": result.woken_checked,
        "woken_after_refall": result.woken_after_refall,
        "dormant_places_checked": result.dormant_places_checked,
        "dormant_place_mismatch": result.dormant_place_mismatch,
        "made_dormant_beside_poi_and_woken": result.made_dormant_beside_poi_and_woken,
        "kept_awake_scored_beyond_far": result.kept_awake_scored_beyond_far,
        "steering_runs": result.steering_runs,
        "full_only_steering_runs": result.full_only_steering_runs,
        "rewind_abandoned_tier_change_prevented": result.rewind_abandoned_tier_change_prevented,
        "changed_rewinds": result.changed_rewinds,
        "stepped": result.stepped,
        "parallel_jobs": result.parallel_jobs,
    })
    .to_string()
}

/// The record of why a character of the recorded visit chose what it did and what its routine is
/// doing, at or before `tick` (or the end of the trace when none is named).
///
/// # Panics
/// If the runtime refuses the trace, or the character does not exist.
pub fn why_visit(character: Option<u32>, tick: Option<u64>) -> String {
    let character = character.unwrap_or(0);
    assert!(
        character < herd_3d::VISIT_CHARACTERS,
        "the visit has characters 0 to {}",
        herd_3d::VISIT_CHARACTERS - 1
    );
    let result = herd_3d::run_visit(false, false, Some(character));
    let why = result
        .whys
        .iter()
        .rev()
        .find(|w| tick.is_none_or(|t| w.tick <= t));
    let doing = result
        .doings
        .iter()
        .rev()
        .find(|d| tick.is_none_or(|t| d.tick <= t));
    let lines = herd_3d::format_visit_why(why, doing, character == herd_3d::GUARD_SLOT);
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

/// The record of why a character of the recorded errand chose what it did, what its routine and
/// overlay are doing, and who moves its body, at or before `tick`.
///
/// # Panics
/// If the runtime refuses the trace, or the character does not exist.
pub fn why_errand(character: Option<u32>, tick: Option<u64>) -> String {
    let character = character.unwrap_or(0);
    assert!(
        character < herd_3d::ERRAND_CHARACTERS,
        "the errand has characters 0 to {}",
        herd_3d::ERRAND_CHARACTERS - 1
    );
    let result = herd_3d::run_errand(false, false, Some(character));
    let why = result
        .whys
        .iter()
        .rev()
        .find(|w| tick.is_none_or(|t| w.tick <= t));
    let doing = result
        .doings
        .iter()
        .rev()
        .find(|d| tick.is_none_or(|t| d.tick <= t));
    let ov_why = result
        .ov_whys
        .iter()
        .rev()
        .find(|w| tick.is_none_or(|t| w.tick <= t));
    let ov_doing = result
        .ov_doings
        .iter()
        .rev()
        .find(|d| tick.is_none_or(|t| d.tick <= t));
    let lines = herd_3d::format_errand_why(character, why, doing, ov_why, ov_doing);
    let mut text = lines.join("\n");
    text.push('\n');
    text
}
