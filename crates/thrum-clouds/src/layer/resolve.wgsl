@group(1) @binding(0) var scene_depth:texture_depth_2d;
@group(2) @binding(0) var<uniform> cloud:CloudParams;
@group(2) @binding(1) var fresh:texture_2d_array<f32>;
@group(2) @binding(2) var fresh_front:texture_2d_array<f32>;
@group(2) @binding(3) var previous:texture_2d_array<f32>;
@group(2) @binding(4) var previous_front:texture_2d_array<f32>;
@group(2) @binding(5) var next:texture_storage_2d_array<rgba16float,write>;
@group(2) @binding(6) var next_front:texture_storage_2d_array<rgba16float,write>;
@group(2) @binding(7) var<uniform> current_storage_scale:f32;
@group(2) @binding(8) var<storage,read> previous_storage_scale:f32;
@group(2) @binding(9) var<storage,read_write> next_storage_scale:f32;

fn retained_in_current_storage(old:vec4<f32>)->vec4<f32> {
    if previous_storage_scale == current_storage_scale { return old; }
    // Transport alpha is dimensionless. Only the retained in-scatter changes
    // storage units, before either a direct carry or a neighbourhood clamp.
    let rgb = old.rgb * (current_storage_scale / previous_storage_scale);
    return vec4(min(rgb,vec3(65504.0)),old.a);
}

struct CloudFresh {
    transport: vec4<f32>,
    front: f32,
    opacity: f32,
    low: vec4<f32>,
    high: vec4<f32>,
}

struct CloudSkyTap { transport:vec4<f32>, front:f32, valid:f32 }

fn fresh_sky_tap(at: vec2<i32>) -> CloudSkyTap {
    for (var slot = 0; slot < 4; slot++) {
        let front = textureLoad(fresh_front, at, slot, 0);
        // All of this block is land before the cloud: nothing was traced, and its transport is old.
        if front.x < 0.0 { break; }
        if front.w <= 0.0 {
            return CloudSkyTap(textureLoad(fresh, at, slot, 0), front.x, 1.0);
        }
    }
    return CloudSkyTap(vec4(0.0, 0.0, 0.0, 1.0), 0.0, 0.0);
}

fn sparse_sky_fresh(at: vec2<i32>, offset: vec2<i32>, stride: i32, traced: bool) -> CloudFresh {
    if traced { return cloud_fresh(at, offset, stride, true); }
    let grid = vec2<f32>(at - offset) / f32(stride);
    let last = (vec2<i32>(cloud.active_extent) - 1 - offset) / stride;
    let base = vec2<i32>(floor(grid));
    let lo = clamp(base, vec2(0), last) * stride + offset;
    let hi = clamp(base + 1, vec2(0), last) * stride + offset;
    let f = fract(grid);
    let a = fresh_sky_tap(lo);
    let b = fresh_sky_tap(vec2(hi.x, lo.y));
    let c = fresh_sky_tap(vec2(lo.x, hi.y));
    let d = fresh_sky_tap(hi);
    let weights = vec4((1.0-f.x)*(1.0-f.y),f.x*(1.0-f.y),(1.0-f.x)*f.y,f.x*f.y)
        * vec4(a.valid,b.valid,c.valid,d.valid);
    let total = dot(weights, vec4(1.0));
    if total == 0.0 {
        let air = vec4(0.0,0.0,0.0,1.0);
        return CloudFresh(air,0.0,0.0,air,air);
    }
    let value = (a.transport*weights.x + b.transport*weights.y + c.transport*weights.z + d.transport*weights.w) / total;
    let front_weights = weights * (1.0 - vec4(a.transport.a,b.transport.a,c.transport.a,d.transport.a));
    let distance = dot(vec4(a.front,b.front,c.front,d.front), front_weights) / max(1e-8,dot(front_weights,vec4(1.0)));
    // On a lattice row or column only two neighbours contribute. An
    // unused bright tap in the next row must not keep an old highlight
    // alive across the entire current row. Invalid taps have no vote either.
    let va = select(value, a.transport, weights.x > 0.0);
    let vb = select(value, b.transport, weights.y > 0.0);
    let vc = select(value, c.transport, weights.z > 0.0);
    let vd = select(value, d.transport, weights.w > 0.0);
    return CloudFresh(value,distance,1.0-value.a,
        min(min(va,vb),min(vc,vd)), max(max(va,vb),max(vc,vd)));
}

fn cloud_fresh(at: vec2<i32>, offset: vec2<i32>, stride: i32, traced: bool) -> CloudFresh {
    if traced {
        let value = textureLoad(fresh, at,0,0);
        let front = textureLoad(fresh_front, at,0,0);
        return CloudFresh(value, front.x, front.y, value, value);
    }

    // Reconstruct on the lattice of this frame's actual traced texels.
    // A block's single sample replicated over the block moves its contour
    // every time the refresh phase changes, most visibly at disocclusions.
    let grid = vec2<f32>(at - offset) / f32(stride);
    let last = (vec2<i32>(cloud.active_extent) - 1 - offset) / stride;
    let base = vec2<i32>(floor(grid));
    let lo = clamp(base, vec2(0), last) * stride + offset;
    let hi = clamp(base + 1, vec2(0), last) * stride + offset;
    let p10 = vec2(hi.x, lo.y);
    let p01 = vec2(lo.x, hi.y);
    let f = fract(grid);
    let v00 = textureLoad(fresh, lo,0,0);
    let v10 = textureLoad(fresh, p10,0,0);
    let v01 = textureLoad(fresh, p01,0,0);
    let v11 = textureLoad(fresh, hi,0,0);
    let value = mix(mix(v00, v10, f.x), mix(v01, v11, f.x), f.y);

    // Clear samples contribute transport but have no front to interpolate.
    let front_weights = vec4((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y),
                             (1.0 - f.x) * f.y, f.x * f.y)
        * (1.0 - vec4(v00.a, v10.a, v01.a, v11.a));
    let fronts = vec4(textureLoad(fresh_front, lo,0,0).x,
                      textureLoad(fresh_front, p10,0,0).x,
                      textureLoad(fresh_front, p01,0,0).x,
                      textureLoad(fresh_front, hi,0,0).x);
    let opacity = dot(front_weights, vec4(1.0));
    let distance = dot(fronts, front_weights) / select(opacity, 1.0, opacity == 0.0);
    return CloudFresh(value, distance, opacity, min(min(v00, v10), min(v01, v11)),
                     max(max(v00, v10), max(v01, v11)));
}
fn cloud_history(field:texture_2d_array<f32>,uv:vec2<f32>)->vec4<f32> {
    let size=vec2<i32>(cloud.active_extent);let at=uv*vec2<f32>(size)-0.5;
    let lo=vec2<i32>(floor(at));let f=fract(at);
    return mix(mix(textureLoad(field,clamp(lo,vec2(0),size-1),0,0),textureLoad(field,clamp(lo+vec2(1,0),vec2(0),size-1),0,0),f.x),mix(textureLoad(field,clamp(lo+vec2(0,1),vec2(0),size-1),0,0),textureLoad(field,clamp(lo+vec2(1),vec2(0),size-1),0,0),f.x),f.y);
}
fn ground_sky_reactive(texel: vec2<u32>, transmittance: f32, front: f32) -> f32 {
    let opacity = 1.0 - transmittance;
    if opacity <= 0.0 || cloud.temporal.x == 0u { return opacity; }

    let uv = cloud_ground_texel_uv(texel);
    let far = cloud.inverse_raster * vec4(uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
    let ray = normalize(far.xyz / far.w - view.camera.xyz);
    let point = view.camera.xyz + ray * front * 1000.0 - vec3(cloud.drift.z, 0.0, cloud.drift.w);
    let clip = cloud.previous_raster * vec4(point, 1.0);
    let old_uv = clip.xy / clip.w * vec2(0.5, -0.5) + 0.5;
    if clip.w <= 0.0 || any(old_uv < vec2(0.0)) || any(old_uv > vec2(1.0)) { return opacity; }

    var ignored_front = vec4(0.0);
    let old = cloud_ground_sky(previous, previous_front, old_uv, &ignored_front);
    if old.a < 0.0 { return opacity; }
    return opacity * abs(transmittance - old.a);
}

// The mixed block has a sample at each exact surface stop, traced on its
// refresh phase or kept by the trace from history. All-sky blocks encode their
// age below zero; mixed blocks keep it in the whole part of the reactive word.
fn resolve_sparse_sky(texel: vec2<u32>) {
    let at = vec2<i32>(texel);
    let depths = cloud_block_depths(scene_depth, texel);
    if any(depths > vec4(0.0)) {
        if all(depths > vec4(0.0)) {
            let m0 = textureLoad(fresh_front, at, 0, 0);
            if m0.y == 0.0 && m0.w == 0.0 {
                // Land in front of the cloud and the ground medium took identity
                // without a march. Mark every stop so none is carried later.
                for (var slot = 0; slot < 4; slot++) {
                    textureStore(next_front, at, slot, vec4(-1.0, 0.0, 0.0, 0.0));
                }
                return;
            }
        }
        for (var slot = 0; slot < 4; slot++) {
            let value = textureLoad(fresh, at, slot, 0);
            let metadata = textureLoad(fresh_front, at, slot, 0);
            let age = select(0.0, -metadata.z, metadata.z < 0.0);
            textureStore(next, at, slot, value);
            textureStore(next_front, at, slot, vec4(metadata.xy, age + min(metadata.y, 0.999), metadata.w));
        }
        return;
    }
    let stride = cloud.temporal.z;
    let phase = cloud.temporal.y % (stride * stride);
    let offset = vec2(phase % stride, phase / stride);
    let traced = cloud.temporal.w != 0u || all(texel % stride == offset);
    let sample = sparse_sky_fresh(at, vec2<i32>(offset), i32(stride), traced);
    var value = sample.transport;
    var distance = sample.front;
    var reactive = sample.opacity;
    var age = select(f32(stride * stride - 1u), 0.0, traced);
    if cloud.temporal.x != 0u {
        let uv = cloud_ground_texel_uv(texel);
        let hit = cloud.inverse_raster * vec4(uv*vec2(2.0,-2.0)+vec2(-1.0,1.0),0.0,1.0);
        let ray = normalize(hit.xyz/hit.w-view.camera.xyz);
        let sky_clip = cloud.previous_raster * vec4(ray,0.0);
        if sky_clip.w > 0.0 {
            let size = vec2<f32>(cloud.active_extent);
            let sky_uv = sky_clip.xy/sky_clip.w*vec2(0.5,-0.5)+0.5;
            let sky_at = vec2<i32>(clamp(sky_uv*size,vec2(0.0),size-1.0));
            let retained = textureLoad(previous_front, sky_at, 0, 0);
            let previous_distance = select(sample.front, retained.x, !traced && retained.w < 0.0 && retained.y > 0.0);
            let point = select(vec4(ray,0.0),vec4(view.camera.xyz + ray*previous_distance*1000.0
                - vec3(cloud.drift.z,0.0,cloud.drift.w),1.0),previous_distance>0.0);
            let clip = cloud.previous_raster*point;
            let old_uv = clip.xy/max(clip.w,1e-8)*vec2(0.5,-0.5)+0.5;
            if clip.w>0.0 && all(old_uv>=vec2(0.0)) && all(old_uv<=vec2(1.0)) {
                let old_at = vec2<i32>(clamp(old_uv*size,vec2(0.0),size-1.0));
                let old_front = textureLoad(previous_front,old_at,0,0);
                if old_front.w < 0.0 {
                    let old = textureLoad(previous,old_at,0,0);
                    let current_clip = view.unjittered * select(vec4(ray,0.0),
                        vec4(view.camera.xyz + ray*previous_distance*1000.0,1.0),previous_distance>0.0);
                    let previous_clip = view.previous * point;
                    let motion = 0.5 * length((previous_clip.xy/max(previous_clip.w,1e-8)
                        - current_clip.xy/max(current_clip.w,1e-8)) * size);
                    let old_age = -1.0-old_front.w;
                    let age_limit = f32(stride*stride-1u);
                    let depth_matches = sample.opacity > 0.0 && old_front.y > 0.0
                        && abs(old_front.x-sample.front) < max(0.25,0.12*sample.front);
                    let opacity_diff = abs(old.a - sample.transport.a);
                    let coherent_steady = motion < 0.5
                        && opacity_diff < 0.08
                        && (depth_matches || (sample.opacity == 0.0 && old_front.y == 0.0));
                    let bound_history = cloud.temporal.x > 1u;
                    if !traced && old_age < age_limit {
                        let both_clear = sample.opacity == 0.0 && old_front.y == 0.0;
                        if coherent_steady && !bound_history {
                            // A cache fill can change the illumination even at
                            // the same tick and unchanged optical depth. Keep
                            // sub-lattice detail only within the light range
                            // of this phase, in current storage units.
                            let retained = retained_in_current_storage(old);
                            // Even the contributing taps can straddle a
                            // moving shadow. Limit the retained contrast in
                            // opaque interiors without changing the contour.
                            let fresh_rgb = sample.transport.rgb;
                            let bounded = clamp(retained.rgb, sample.low.rgb, sample.high.rgb);
                            let delta = bounded - fresh_rgb;
                            let limit = 0.02 * fresh_rgb;
                            let interior = smoothstep(0.75, 0.98, sample.opacity);
                            value = vec4(mix(bounded, fresh_rgb + clamp(delta, -limit, limit), interior), retained.a);
                            distance = old_front.x;
                            age = old_age + 1.0;
                        } else if depth_matches || both_clear {
                            // When weather or camera motion changes optical
                            // depth or radiance, blend smoothly back to the
                            // bilinear fresh sample instead of clamping stale
                            // history to a flat 2x2 corner extremum, and never
                            // reset an untraced texel's age to zero.
                            let retained = retained_in_current_storage(old);
                            let rgb_diff = length(retained.rgb - sample.transport.rgb)
                                / max(0.05, max(length(retained.rgb), length(sample.transport.rgb)));
                            let rgb_agreement = 1.0 - smoothstep(0.06, 0.25, rgb_diff);
                            let agreement = (1.0 - smoothstep(0.025, 0.15, opacity_diff)) * rgb_agreement;
                            let motion_weight = 1.0 - smoothstep(0.5, f32(stride), motion);
                            let weight = agreement * motion_weight;
                            if weight > 0.0 {
                                let bounded = clamp(retained, sample.low, sample.high);
                                let fresh_rgb = sample.transport.rgb;
                                let delta = bounded.rgb - fresh_rgb;
                                let limit = 0.02 * fresh_rgb;
                                let interior = smoothstep(0.75, 0.98, sample.opacity);
                                let limited = vec4(
                                    mix(bounded.rgb, fresh_rgb + clamp(delta, -limit, limit), interior),
                                    bounded.a,
                                );
                                value = mix(value, limited, weight);
                                distance = select(sample.front, old_front.x, depth_matches && motion < 0.5);
                                age = old_age + 1.0;
                            } else {
                                age = age_limit;
                            }
                        } else {
                            age = age_limit;
                        }
                    } else if !traced {
                        age = age_limit;
                    }
                    reactive = abs(value.a-old.a)*(1.0-value.a);
                }
            }
        }
    }
    textureStore(next,at,0,value);
    textureStore(next_front,at,0,vec4(distance,1.0-value.a,reactive,-1.0-age));
}

@compute @workgroup_size(8,8)
fn resolve(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=cloud.active_extent;if any(id.xy>=size) {return;}
    let at=vec2<i32>(id.xy);
    if all(id.xy == vec2(0u)) { next_storage_scale = current_storage_scale; }
    if cloud.sparse_stops != 0u {
        resolve_sparse_sky(id.xy);
        return;
    }
    if cloud.per_pixel_stops != 0u {
        // Each sky slot is the same whole ray. Reproject it once per texel.
        var sky_reactive = -1.0;
        for (var slot = 0; slot < 4; slot++) {
            let value = textureLoad(fresh, at, slot, 0);
            let metadata = textureLoad(fresh_front, at, slot, 0);
            var reactive = metadata.y;
            if metadata.w == 0.0 {
                if sky_reactive < 0.0 {
                    sky_reactive = ground_sky_reactive(id.xy, value.a, metadata.x);
                }
                reactive = sky_reactive;
            }
            textureStore(next, at, slot, value);
            textureStore(next_front, at, slot, vec4(metadata.xy, reactive, metadata.w));
        }
        return;
    }
    let stride = cloud.temporal.z;
    let phase = cloud.temporal.y % (stride * stride);
    let offset = vec2(phase % stride, phase / stride);
    let traced = cloud.temporal.w != 0u || all(id.xy % stride == offset);
    let sample = cloud_fresh(at, vec2<i32>(offset), i32(stride), traced);
    var value = sample.transport;
    var front = sample.front;
    var reactive=1.0-value.a;
    var age=0.0;
    if cloud.temporal.x!=0u {
        let uv=(vec2<f32>(id.xy)+0.5)/vec2<f32>(size);
        let far=cloud.inverse_raster*vec4(uv*vec2(2.0,-2.0)+vec2(-1.0,1.0),0.0,1.0);
        let ray=normalize(far.xyz/far.w-view.camera.xyz);
        // Reproject a retained front independently of this phase's sparse
        // lattice. An isolated front can lie between all four fresh taps.
        let sky_clip = cloud.previous_raster * vec4(ray, 0.0);
        let sky_uv = sky_clip.xy / max(sky_clip.w, 1e-6) * vec2(0.5, -0.5) + 0.5;
        let sky_at = vec2<i32>(clamp(sky_uv * vec2<f32>(size), vec2(0.0), vec2<f32>(size - 1u)));
        var distance = sample.front;
        if !traced && sky_clip.w > 0.0 && all(sky_uv >= vec2(0.0)) && all(sky_uv <= vec2(1.0)) {
            let retained_front = textureLoad(previous_front, sky_at,0,0);
            if retained_front.y > 0.0 {
                distance = retained_front.x;
            }
        }
        let point = select(vec4(ray, 0.0), vec4(view.camera.xyz + ray * distance * 1000.0
            - vec3(cloud.drift.z, 0.0, cloud.drift.w), 1.0), distance > 0.0);
        let clip = cloud.previous_raster * point;
        let old_uv=clip.xy/clip.w*vec2(0.5,-0.5)+0.5;
        if clip.w>0.0 && all(old_uv>=vec2(0.0)) && all(old_uv<=vec2(1.0)) {
            let old=cloud_history(previous,old_uv);
            let old_front=cloud_history(previous_front,old_uv);
            // A vanished front is a disocclusion, never a carried opaque cloud.
            let displacement = (old_uv - uv) * vec2<f32>(size);
            let old_at = vec2<i32>(clamp(old_uv * vec2<f32>(size), vec2(0.0), vec2<f32>(size - 1u)));
            let retained_front = textureLoad(previous_front, old_at,0,0);
            let max_age = f32(stride * stride - 1u);
            let bound_history = cloud.temporal.x > 1u;
            if !traced && all(abs(displacement) < vec2(0.5)) && retained_front.w < max_age {
                // Keep a stable texel through the refresh cycle. Repeated
                // interpolation or clipping to the changing sparse lattice
                // would erase detail that the current phase did not sample.
                // Under a global change over tolerance, bound the retained
                // sample to the current phase's fresh neighbourhood.
                let retained = retained_in_current_storage(textureLoad(previous, old_at,0,0));
                value = select(retained, clamp(retained, sample.low, sample.high), bound_history);
                front = retained_front.x;
                age = retained_front.w + 1.0;
                reactive = 0.0;
            } else if old_front.y > 0.0 && sample.opacity > 0.0 {
                if !traced {
                    // A large change in sampling position or optical depth makes
                    // the old contour less representative of this ray.
                    let motion = length(displacement);
                    let positional_agreement = 1.0 - smoothstep(0.5, f32(stride), motion);
                    let opacity_agreement = 1.0 - smoothstep(0.025, 0.15, abs(old.a - value.a));
                    let history_weight = positional_agreement * opacity_agreement;
                    value = mix(value, clamp(retained_in_current_storage(old), sample.low, sample.high), history_weight);
                    if history_weight > 0.0 {
                        age = min(old_front.w + 1.0, max_age);
                    }
                }
                reactive=abs(value.a-old.a)*(1.0-value.a);
            }
        }
    }
    textureStore(next,at,0,value);
    textureStore(next_front,at,0,vec4(front,1.0-value.a,reactive,age));
}
