@group(0) @binding(9) var history_lo_out: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(10) var history_hi_out: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(11) var history_lo: texture_2d_array<f32>;
@group(0) @binding(12) var history_hi: texture_2d_array<f32>;
@group(0) @binding(15) var<uniform> volume_history: VolumeHistory;

// Only the shadowed solar source needs temporal filtering in air alone.
// Extinction and the sky source are deterministic at the cell centre. Keep
// a source density, rather than accumulated in-scatter, in the history.
fn volume_source_history(point: vec3<f32>, lo: vec4<f32>, hi: vec4<f32>) -> array<vec4<f32>, 2> {
    let fresh = array(lo, hi);
    if volume_history.previous_eye_valid.w == 0.0 { return fresh; }
    let clip = volume_history.previous_view_projection * vec4(point, 1.0);
    if clip.w <= 0.0 || any(abs(clip.xy) >= vec2(clip.w)) { return fresh; }
    let distance = length(point - volume_history.previous_eye_valid.xyz);
    if distance >= 32000.0 { return fresh; }
    let uv = clip.xy / clip.w * vec2(0.5, -0.5) + vec2(0.5);
    let coordinate = max(0.0, volume_coordinate(distance) - 0.5);
    let lower = i32(floor(coordinate));
    let upper = min(lower + 1, i32(VOLUME_INTERVALS - 1u));
    let t = fract(coordinate);
    let old_lo = mix(textureSampleLevel(history_lo, lut_sampler, uv, lower, 0.0),
        textureSampleLevel(history_lo, lut_sampler, uv, upper, 0.0), t);
    let old_hi = mix(textureSampleLevel(history_hi, lut_sampler, uv, lower, 0.0),
        textureSampleLevel(history_hi, lut_sampler, uv, upper, 0.0), t);
    // The signed source uses the same gain on both sides before fp16 storage.
    // A majority of the current measurement keeps history responsive at cuts
    // and disocclusions, while filtering the per-frame shadow sample.
    return array(mix(lo, old_lo, 0.40), mix(hi, old_hi, 0.40));
}

@compute @workgroup_size(AERIAL_WORKGROUP_EDGE, AERIAL_WORKGROUP_EDGE)
fn view_volume_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(scatter_out);
    if any(id.xy >= size) { return; }
    let xy = vec2<i32>(id.xy);
    let uv = (vec2<f32>(id.xy) + 0.5) / vec2<f32>(size);
    let ndc = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let far = atmosphere.inverse_view_projection * vec4(ndc, 0.0, 1.0);
    let eye = atmosphere.camera_altitude.xyz;
    let direction = normalize(far.xyz / far.w - eye);
    let h = atmosphere.camera_altitude.w;
    let origin = vec3(0.0, h, 0.0);
    let sun = atmosphere.sun_lux.xyz;
    let phase = medium_phase(dot(direction, sun));
    let limit = min(32000.0, top_distance(h, direction.y));
    let cloud_projection = volume_cloud_projection(direction);
    let sky = volume_sky_light();
    var baseline = empty_ray();
    var joint_medium = empty_ray();
    var multi_ray = empty_ray();
    var unshadowed_ray = empty_ray();
    var relative = 1.0;
    var has_medium = false;
    var correction = empty_ray();
    var throughput = vec3(1.0);
    var night_throughput = 1.0;
    var baseline_night_throughput = 1.0;
    var baseline_night = 0.0;
    var ambient = 0.0;
    var reflected_source = 0.0;
    var reflected_length = 0.0;
    var night = 0.0;
    let resolve_base = i32(VOLUME_INTERVALS + 2u);
    let resolve_stride = VOLUME_INTERVALS / VOLUME_RESOLVE_INTERVALS;
    textureStore(scatter_out, xy, 0, vec4(0.0));
    textureStore(trans_out, xy, 0, vec4(throughput, night));
    textureStore(scatter_out, xy, resolve_base, vec4(0.0));
    textureStore(trans_out, xy, resolve_base, vec4(0.0));

    for (var layer = 0u; layer < VOLUME_INTERVALS; layer++) {
        let start = min(volume_distance(layer), limit);
        let end = min(volume_distance(layer + 1u), limit);
        let delta = end - start;
        let middle = 0.5 * (start + end);
        var source = array(vec4(0.0), vec4(0.0));
        if delta > 0.0 {
            let point = origin + direction * middle;
            let altitude = aerial_altitude(point);
            let densities = medium_densities(altitude);
            let mu = local_sun_mu(point, sun);
            let direct = aerial_sun_pair(altitude, mu);
            let uv = aerosol_multiple_uv(altitude, mu);
            let jitter = volume_shadow_jitter(id.xy, layer, volume_history.current_view_forward_phase.w);
            let sample_distance = mix(start, end, jitter);
            let world = eye + direction * sample_distance;
            let terrain = volume_terrain_visibility(world, sample_distance)
                * volume_ground_visibility(world, sample_distance);
            let cloud_vis = volume_cloud_visibility(eye, direction, cloud_projection, start, end);
            let visibility = terrain * cloud_vis;
            let sigma_lo = extinction(densities, 0u);
            let sigma_hi = extinction(densities, 1u);
            let rayleigh_lo = RAYLEIGH_BETA[0] * densities.x;
            let rayleigh_hi = RAYLEIGH_BETA[1] * densities.x;
            let mie_lo = aerosol.scattering[0] * densities.y;
            let mie_hi = aerosol.scattering[1] * densities.y;
            let single_lo = (rayleigh_lo * phase.x + mie_lo * phase.y) * direct[0];
            let single_hi = (rayleigh_hi * phase.x + mie_hi * phase.y) * direct[1];
            let clear_lo = (rayleigh_lo + mie_lo) * spectral_lut(uv, 0u, multiple_scattering, lut_sampler) / MULTIPLE_LUT_GAIN;
            let clear_hi = (rayleigh_hi + mie_hi) * spectral_lut(uv, 1u, multiple_scattering, lut_sampler) / MULTIPLE_LUT_GAIN;
            // Preserve the clear baseline for the terminal sky subtraction.
            // This diffuse difference is instantaneous. Only the direct
            // shadow below is jittered and belongs in the history.
            let cover = sky.y * volume_sky_cover(eye.y + direction.y * middle);
            let add_lo = cover * ((rayleigh_lo + mie_lo) * sky.x - clear_lo);
            let add_hi = cover * ((rayleigh_hi + mie_hi) * sky.x - clear_hi);
            let multi_lo = clear_lo + add_lo;
            let multi_hi = clear_hi + add_hi;
            let change = (visibility - 1.0) * VOLUME_HISTORY_GAIN;
            source = volume_source_history(eye + direction * middle, single_lo * change, single_hi * change);
            // Clamp stale source density to the amount of sunlight available in
            // the new cell. Air above a shadow can never gain negative sunlight.
            source[0] = clamp(source[0], -single_lo * VOLUME_HISTORY_GAIN, vec4(0.0));
            source[1] = clamp(source[1], -single_hi * VOLUME_HISTORY_GAIN, vec4(0.0));
            let air_cloud_lo = single_lo * cloud_vis + multi_lo;
            let air_cloud_hi = single_hi * cloud_vis + multi_hi;
            var medium = vec3(0.0);
            if VOLUME_HAS_MEDIUM {
                let cell = medium_cell(xy, layer, eye + direction * middle);
                medium = cell.xyz;
                if !has_medium && any(medium != vec3(0.0)) {
                    has_medium = true;
                    joint_medium.lo = Segment(baseline.lo.radiance + correction.lo.radiance, baseline.lo.transmission);
                    joint_medium.hi = Segment(baseline.hi.radiance + correction.hi.radiance, baseline.hi.transmission);
                }
                if has_medium {
                    var medium_sun = 1.0;
                    if medium.y > 0.0 || cell.w > 0.0 {
                        // The medium coefficient represents the whole segment.
                        // Resolve direct shadow over that same support instead
                        // of lighting all the condensate from one moving jitter.
                        medium_sun = medium_shadow(eye, direction, start, end);
                    }
                    // The scattering angles differ. The Sun's visibility
                    // at this parcel does not. Apply it before filtering.
                    reflected_source += cell.w * medium_sun * delta;
                    joint_medium.lo = extend_ray(joint_medium.lo, joint_step(single_lo + multi_lo + source[0] / VOLUME_HISTORY_GAIN, sigma_lo, direct[0], medium, medium_sun, delta));
                    joint_medium.hi = extend_ray(joint_medium.hi, joint_step(single_hi + multi_hi + source[1] / VOLUME_HISTORY_GAIN, sigma_hi, direct[1], medium, medium_sun, delta));
                    // Shade's ground_medium already attenuates medium.y by cloud+fog
                    // optical depth; apply cloud_vis only to dry-air single scatter.
                    unshadowed_ray.lo = extend_ray(unshadowed_ray.lo, joint_step(air_cloud_lo, sigma_lo, direct[0], medium, 1.0, delta));
                    unshadowed_ray.hi = extend_ray(unshadowed_ray.hi, joint_step(air_cloud_hi, sigma_hi, direct[1], medium, 1.0, delta));
                }
                relative *= exp(-medium.x * delta);
            }
            if !has_medium {
                unshadowed_ray.lo = extend_ray(unshadowed_ray.lo, integrate_segment(air_cloud_lo, sigma_lo, delta));
                unshadowed_ray.hi = extend_ray(unshadowed_ray.hi, integrate_segment(air_cloud_hi, sigma_hi, delta));
            }
            multi_ray.lo = extend_ray(multi_ray.lo, integrate_segment(multi_lo, sigma_lo + vec4(medium.x), delta));
            multi_ray.hi = extend_ray(multi_ray.hi, integrate_segment(multi_hi, sigma_hi + vec4(medium.x), delta));
            baseline.lo = extend_ray(baseline.lo, integrate_segment(single_lo + clear_lo, sigma_lo, delta));
            baseline.hi = extend_ray(baseline.hi, integrate_segment(single_hi + clear_hi, sigma_hi, delta));
            correction.lo = extend_ray(correction.lo, integrate_segment(source[0] / VOLUME_HISTORY_GAIN + add_lo, sigma_lo, delta));
            correction.hi = extend_ray(correction.hi, integrate_segment(source[1] / VOLUME_HISTORY_GAIN + add_hi, sigma_hi, delta));
            throughput *= exp(-surface_extinction(densities) * delta);
            if night_control.x != 0u || VOLUME_HAS_MEDIUM {
                let sigma = sigma_hi.x + medium.x;
                let trans = exp(-0.5 * sigma * delta);
                if night_control.x != 0u {
                    let source = aerosol_night_source(max(0.0, altitude),
                        local_sun_mu(point, direction), lut_sampler) * delta;
                    night += night_throughput * source * trans;
                    if VOLUME_HAS_MEDIUM {
                        let clear_trans = exp(-0.5 * sigma_hi.x * delta);
                        baseline_night += baseline_night_throughput * source * clear_trans;
                        baseline_night_throughput *= clear_trans * clear_trans;
                    }
                }
                if VOLUME_HAS_MEDIUM && medium.z != 0.0 {
                    let integral = (1.0 - trans * trans) / max(sigma, 1e-12);
                    ambient += night_throughput * medium.z * integral;
                }
                night_throughput *= trans * trans;
            }
        }
        reflected_length += delta;
        textureStore(history_lo_out, xy, i32(layer), source[0]);
        textureStore(history_hi_out, xy, i32(layer), source[1]);
        var joint = project_spectrum(baseline.lo.radiance + correction.lo.radiance,
            baseline.hi.radiance + correction.hi.radiance);
        if has_medium { joint = project_spectrum(joint_medium.lo.radiance, joint_medium.hi.radiance); }
        textureStore(scatter_out, xy, i32(layer + 1u), vec4(joint * SKY_LUT_GAIN, ambient));
        textureStore(trans_out, xy, i32(layer + 1u), vec4(throughput * relative, night_aerial_radiance(night)));
        let slice = layer + 1u;
        if slice % resolve_stride == 0u {
            let bank_layer = resolve_base + i32(slice / resolve_stride);
            let m_rgb = project_spectrum(multi_ray.lo.radiance, multi_ray.hi.radiance);
            let t_unshadowed_rgb = project_spectrum(unshadowed_ray.lo.radiance, unshadowed_ray.hi.radiance);
            let u_rgb = max(vec3(0.0), t_unshadowed_rgb - m_rgb);
            // RGB holds cumulative forward light. A is the lit reflected
            // kernel per metre in this interval, shared by the mirror.
            // A double-depth probe averages two cells over their lengths.
            let k = reflected_source / max(1e-6, reflected_length);
            textureStore(scatter_out, xy, bank_layer, vec4(min(u_rgb * SKY_LUT_GAIN, vec3(MAX_FINITE_HALF)), min(k, MAX_FINITE_HALF)));
            reflected_source = 0.0;
            reflected_length = 0.0;
            // The forward reader needs the medium's own opacity to
            // distinguish a mist crossing from an equally long clear ray.
            textureStore(trans_out, xy, bank_layer,
                vec4(min(m_rgb * SKY_LUT_GAIN, vec3(MAX_FINITE_HALF)), 1.0 - relative));
        }
    }
    let baseline_rgb = project_spectrum(baseline.lo.radiance, baseline.hi.radiance);
    var joint_rgb = project_spectrum(baseline.lo.radiance + correction.lo.radiance,
        baseline.hi.radiance + correction.hi.radiance);
    if has_medium { joint_rgb = project_spectrum(joint_medium.lo.radiance, joint_medium.hi.radiance); }
    let terminal = vec4((joint_rgb - relative * baseline_rgb) * SKY_LUT_GAIN, relative);
    let terminal_layer = i32(VOLUME_INTERVALS + 1u);
    textureStore(scatter_out, xy, terminal_layer, terminal);
    var diffuse = 0.0;
    if VOLUME_HAS_MEDIUM { diffuse = ambient + (night - relative * baseline_night) / NIGHT_LUT_GAIN; }
    // The deck shades the air past the volume as it does the air before it.
    let shaded = clamp(dot(joint_rgb, REC709_LUMA) / max(dot(baseline_rgb, REC709_LUMA), 1e-20), 0.0, 1.0);
    let beyond = aerial_light_beyond(origin, direction, sun, phase) * shaded;
    textureStore(trans_out, xy, terminal_layer, vec4(beyond, diffuse));
}

fn medium_shadow(eye: vec3<f32>, direction: vec3<f32>, start: f32, end: f32) -> f32 {
    // Three-point Gauss–Legendre integration on the segment. Unshadowed
    // cells still yield one, and fully occluded cells still yield zero.
    let a = mix(start, end, 0.112701665);
    let b = mix(start, end, 0.5);
    let c = mix(start, end, 0.887298335);
    let pa = eye + direction * a;
    let pb = eye + direction * b;
    let pc = eye + direction * c;
    let va = volume_medium_visibility(pa, a);
    let vb = volume_medium_visibility(pb, b);
    let vc = volume_medium_visibility(pc, c);
    return (5.0 * (va + vc) + 8.0 * vb) / 18.0;
}

fn joint_step(source: vec4<f32>, sigma: vec4<f32>, direct: vec4<f32>,
              medium: vec3<f32>, sun_visibility: f32, delta: f32) -> Segment {
    return integrate_segment(source + medium.y * direct * sun_visibility, sigma + vec4(medium.x), delta);
}
