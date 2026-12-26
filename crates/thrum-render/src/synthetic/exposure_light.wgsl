// How the camera exposes for a light, shared by the incident meter and the camera's eye.
struct Policy {
    inverse_compensation_min_max: vec4<f32>,
    mode: u32,
    pre_exposure: f32,
    // 0 without atmosphere, 1 standard, 2 adapt to broad cloud cover.
    atmosphere: u32,
    // SDR tone map in bits 0-7, display overlay in bits 8-15.
    display_selectors: u32,
    medium_factor: vec3<f32>,
    meter_storage_floor: f32,
}
// Krawczyk, Myszkowski and Seidel (2005) key value, applied to the mid-grey
// luminance of the metered illuminance. Dimming starts below 1,000 lux.
fn key_value(lux: f32) -> f32 {
    let luminance = 0.18 * lux / 3.14159265;
    return 1.03 - 2.0 / (2.0 + log2(luminance + 1.0) * 0.30103);
}
// The camera's eye: what it has settled to, and what its reading is held against.
struct Eye {
    // The light it has settled to, in log2 lux on a mid-grey picture, then 1 once there is one.
    seen: f32,
    settled: f32,
    // The stops by which a sky drawn brighter than it is raised the reading.
    lifted: f32,
    // From the resolve: the light on open ground, in lux, and the share of the sky that is covered.
    ground_lux: f32,
    covered: f32,
    // The stops that were asked for on top of the reading in the last picture that eased its gain.
    asked: f32,
    padding: array<f32, 2>,
}
// The light the camera exposes for. An eye follows the picture where it is stops away from what the
// light on open ground would show: under a roof by day, or among lamps by night. A sky that was only
// drawn brighter does not darken the ground under it, and a cloud that hides it is not drawn so.
fn seen_light(eye: Eye) -> f32 {
    if eye.settled == 0.0 { return eye.ground_lux; }
    let brighter = clamp(eye.seen - log2(max(eye.ground_lux, 1e-6)), -6.0, 12.0);
    let apart = select(brighter, max(brighter - eye.lifted * (1.0 - eye.covered), 0.0), brighter > 0.0);
    return eye.ground_lux * exp2(mix(followed(apart), followed_under_deck(apart), eye.covered)
        - night_sight(eye.ground_lux, apart));
}
// An eye that is used to the night sees more by one lamp than by that light at dusk, so it goes this many
// stops less far toward the light of a lamp once there is hardly any in the sky.
fn night_sight(ground_lux: f32, apart: f32) -> f32 {
    return 1.5 * smoothstep(1.0, 4.0, apart) * (1.0 - smoothstep(2.0, 32.0, ground_lux));
}
fn followed(apart: f32) -> f32 {
    return apart * smoothstep(1.0, 3.0, abs(apart));
}
// A deck outshines the ground it lights by 2.5 stops in every view of it. A picture of such a day shows
// the ground as softly lit as it is and the deck nearly white, so the eye goes only far enough to keep
// the deck's shape. What outshines the deck itself is a lamp, and the eye follows that whole.
fn followed_under_deck(apart: f32) -> f32 {
    if apart <= 0.0 { return followed(apart); }
    return apart * mix(0.1, 1.0, smoothstep(4.0, 7.0, apart));
}
// How many stops the low-light key already darkens a picture lit by this many lux.
fn key_stops(lux: f32) -> f32 {
    return max(0.0, -log2(key_value(lux) / key_value(ADAPTED_LUX)));
}
// The EV for a light in lux, before the camera's bounds: the one its storage scale follows, then the
// one it shows.
fn camera_ev(lux: f32, compensation: f32, low_light: bool) -> vec2<f32> {
    // Key the real illuminance. The positive guard only protects log2.
    var ev = log2(max(lux * INCIDENT_METER_LUX_SCALE, 1e-20)) - compensation;
    if !low_light { return vec2(ev); }
    ev += key_stops(lux);
    // Compress the camera's gain at very low scene keys while preserving the pre-grade scale for
    // dim HDR storage.
    let depth = max(0.0, 1.5 - (ev + compensation));
    return vec2(ev, ev + 0.125 * depth * (depth / (1.0 + depth)));
}
