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
// The light the camera exposes for, given the eye's settled reading: log2 lux, then whether there is
// one, then the stops by which a sky drawn brighter than it is raised the reading. An eye follows the picture
// where it is stops away from what the light on open ground would show: under a roof by day, or
// among lamps by night. A sky that was only drawn brighter does not darken the ground under it.
fn seen_light(measured: f32, eye: vec3<f32>) -> f32 {
    if eye.y == 0.0 { return measured; }
    let brighter = clamp(eye.x - log2(max(measured, 1e-6)), -6.0, 12.0);
    let apart = select(brighter,max(brighter-eye.z,0.0),brighter > 0.0);
    return measured * exp2(apart * smoothstep(1.0, 3.0, abs(apart)));
}
// The EV for a light in lux, before the camera's bounds: the one its storage scale follows, then the
// one it shows.
fn camera_ev(lux: f32, compensation: f32, low_light: bool) -> vec2<f32> {
    // Key the real illuminance. The positive guard only protects log2.
    var ev = log2(max(lux * INCIDENT_METER_LUX_SCALE, 1e-20)) - compensation;
    if !low_light { return vec2(ev); }
    ev -= min(0.0, log2(key_value(lux) / key_value(ADAPTED_LUX)));
    // Compress the camera's gain at very low scene keys while preserving the pre-grade scale for
    // dim HDR storage.
    let depth = max(0.0, 1.5 - (ev + compensation));
    return vec2(ev, ev + 0.125 * depth * (depth / (1.0 + depth)));
}
