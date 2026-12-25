@group(0) @binding(5) var<uniform> previous_exposure: ExposureSample;
const WORLD_LIGHT_ADAPTING: u32 = 32u;

// Meter display gain against an open receiver under the whole sky, independently of local cloud
// shade. `caught` is the share of the Sun that the metered surface catches, so that this and the
// reading it replaces are of one surface.
fn adapt_world_light_ev(raw_ev: f32, caught: f32) -> vec2<f32> {
    let limits = policy.inverse_compensation_min_max;
    let low_light = (policy.mode & (EXPOSURE_FACES_SUN - 1u)) == EXPOSURE_LOW_LIGHT;
    let clear_sky = environment_light.sky_diffuse[2].w == 0.0;
    let clear_ground = environment_light.sky_diffuse[3].w;
    var desired_ev = raw_ev;
    if !clear_sky && clear_ground > 1e-8 && eye.ground_lux > 1e-8 {
        let sun = dot(directional.irradiance.rgb, REC709_LUMA);
        let direct = sun * caught;
        let clear = clear_ground + sun * (caught - max(0.0, directional.direction_to_light.y));
        let diffuse = dot(environment_light.horizontal_irradiance.rgb, REC709_LUMA);
        let cover = environment_light.sky_diffuse[4].w;
        var open = clear;
        var darker = 0.0;
        if policy.atmosphere == 2u {
            // Estimate the light across the whole sky using its projected
            // open fraction. A small cloud crossing the solar disc should
            // not re-key the scene. Follow broad loss of daylight, and leave
            // the picture darker by half of it in stops.
            open = clamp(diffuse + direct * (1.0 - cover), 1e-8, clear);
            darker = min(0.5 * log2(clear / open), 1.6);
            if low_light {
                // In the open the bright west holds a picture of dusk down, and
                // a deck hides it. Without this a closed sky grows brighter as
                // the Sun sets. The low-light key takes over as night falls, so
                // the two never add up to a black picture.
                let dusk = 1.0 - smoothstep(-0.02, 0.08, directional.direction_to_light.y);
                darker = min(darker + 0.8 * cover * dusk, 1.8);
                darker *= 1.0 - smoothstep(1.5, 3.5, key_stops(open));
            }
        }
        eye.ground_lux = open;
        eye.covered = cover;
        let broad_diffuse = clamp(log2((direct + diffuse) / clear), 0.0, 0.18);
        desired_ev = camera_ev(seen_light(eye), limits.y, low_light).y + darker + broad_diffuse;
    }
    desired_ev = clamp(desired_ev, limits.z, limits.w);
    // What a game asks for shows at once. Only the light is eased.
    let brighter = limits.y - eye.asked;
    eye.asked = limits.y;
    let previous = vec2(serials.previous_lo, serials.previous_hi);
    let was_adapting = (previous_exposure.metadata.x & WORLD_LIGHT_ADAPTING) != 0u;
    if all(previous == vec2(0u)) ||
        any(previous != previous_exposure.metadata.yz) ||
        (previous_exposure.metadata.x & NOT_METERED) != 0u {
        return vec2(desired_ev, select(0.0, 1.0, !clear_sky));
    }
    let change = desired_ev + brighter - previous_exposure.values.z;
    // A transparent overlay can finish a weather handover already in progress.
    // Changes in clear-sky lighting alone always use the ordinary meter.
    if clear_sky && (!was_adapting || abs(change) <= 0.0005) {
        return vec2(desired_ev, 0.0);
    }
    // Ease display gain only. Keep the current storage scale and the measured
    // light apart from adaptation. A camera cut takes the new reading directly.
    // The current incident meter follows daylight. Keep only a bounded
    // residual for the cloud handover so a solar edit cannot retain night gain.
    let residual = clamp(-change, -0.5, 0.5);
    let delta = clamp(-residual * 0.10, -0.025, 0.025);
    return vec2(desired_ev + residual + delta, 1.0);
}
