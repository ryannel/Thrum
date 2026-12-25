@group(0) @binding(0) var<uniform> frame: AmbientFrame;
@group(0) @binding(1) var device_depth: texture_depth_2d;
@group(0) @binding(2) var linear_depth: texture_2d<f32>;
@group(0) @binding(3) var depth_out: texture_storage_2d<rgba32float, write>;
@group(0) @binding(4) var geometry: texture_2d<f32>;
@group(0) @binding(5) var gathered: texture_storage_2d<rgba32float, write>;
@group(0) @binding(6) var motion: texture_2d<f32>;
@group(0) @binding(7) var previous_history: texture_2d<f32>;
@group(0) @binding(8) var history_out: texture_storage_2d<rg32float, write>;

const HALF_PI = 1.5707963268;
const PI = 3.1415926536;

fn point_at(pixel: vec2<f32>, depth: f32) -> vec3<f32> {
    let clip_xy = pixel / vec2<f32>(frame.extent) * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
    let point = frame.inverse * vec4(clip_xy, depth, 1.0);
    return point.xyz / point.w;
}

@compute @workgroup_size(8, 8)
fn reduce_depth(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= ambient_extent(frame)) { return; }
    let texel = vec2<i32>(id.xy);
    let pixel = ambient_sample_pixel(texel, frame);
    let z = textureLoad(device_depth, pixel, 0);
    if z <= 0.0 {
        textureStore(depth_out, texel, vec4(0.0));
        return;
    }
    let position = vec2<f32>(pixel) + 0.5;
    textureStore(depth_out, texel, vec4(length(point_at(position, z)), z, position));
}

@compute @workgroup_size(8, 8)
fn depth_mip(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(depth_out)) { return; }
    let source = vec2<i32>(id.xy * 2u);
    let bounds = vec2<i32>(textureDimensions(linear_depth)) - 1;
    var nearest = vec4(0.0);
    for (var y = 0; y < 2; y++) {
        for (var x = 0; x < 2; x++) {
            let tap = textureLoad(linear_depth, min(source + vec2(x, y), bounds), 0);
            if tap.x > 0.0 && (nearest.x == 0.0 || tap.x < nearest.x) { nearest = tap; }
        }
    }
    textureStore(depth_out, vec2<i32>(id.xy), nearest);
}

fn derivative(pixel: vec2<i32>, axis: vec2<i32>, depth: f32, point: vec3<f32>) -> vec3<f32> {
    let upper = vec2<i32>(frame.extent) - 1;
    let a = clamp(pixel - axis, vec2(0), upper);
    let b = clamp(pixel + axis, vec2(0), upper);
    let da = textureLoad(device_depth, a, 0);
    let db = textureLoad(device_depth, b, 0);
    let before = da > 0.0 && any(a != pixel);
    let after = db > 0.0 && any(b != pixel);
    let aa = pixel - 2 * axis;
    let bb = pixel + 2 * axis;
    let daa = textureLoad(device_depth, clamp(aa, vec2(0), upper), 0);
    let dbb = textureLoad(device_depth, clamp(bb, vec2(0), upper), 0);
    // Device depth on a single triangle extrapolates linearly in raster space.
    let error_a = select(abs(da - depth), abs(2.0 * da - daa - depth),
        daa > 0.0 && ambient_in_bounds(aa, frame.extent));
    let error_b = select(abs(db - depth), abs(2.0 * db - dbb - depth),
        dbb > 0.0 && ambient_in_bounds(bb, frame.extent));
    if before && after && min(error_a, error_b) * 2.0 + 1e-7 >= max(error_a, error_b) {
        return 0.5 * (point_at(vec2<f32>(b) + 0.5, db) - point_at(vec2<f32>(a) + 0.5, da));
    }
    if before && (!after || error_a < error_b) {
        return point - point_at(vec2<f32>(a) + 0.5, da);
    }
    if after {
        return point_at(vec2<f32>(b) + 0.5, db) - point;
    }
    return point_at(vec2<f32>(pixel + axis) + 0.5, depth) - point;
}

fn oct_encode(n: vec3<f32>) -> vec2<f32> {
    let p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    return select((1.0 - abs(p.yx)) * select(vec2(-1.0), vec2(1.0), p >= vec2(0.0)), p, n.z >= 0.0);
}

fn oct_decode(p: vec2<f32>) -> vec3<f32> {
    let z = 1.0 - abs(p.x) - abs(p.y);
    let v = select((1.0 - abs(p.yx)) * select(vec2(-1.0), vec2(1.0), p >= vec2(0.0)), p, z >= 0.0);
    return normalize(vec3(v, z));
}

fn sectors(first: f32, last: f32) -> u32 {
    let lower = u32(clamp(floor(first), 0.0, 15.0));
    let upper = u32(clamp(ceil(last), 0.0, 16.0));
    return ((1u << upper) - 1u) & ~((1u << lower) - 1u);
}

@compute @workgroup_size(8, 8)
fn gather(@builtin(global_invocation_id) id: vec3<u32>) {
    let extent = ambient_extent(frame);
    if any(id.xy >= extent) { return; }
    let texel = vec2<i32>(id.xy);
    let depth = textureLoad(linear_depth, texel, 0).xy;
    if depth.x == 0.0 {
        store_contact(texel, vec4(1.0, 0.0, 0.0, 0.0));
        return;
    }
    // A held thing and the world do not darken each other, for it is not where it is drawn. It is
    // drawn at a quarter of its size, and so are its own creases.
    let in_hand = depth.x < frame.hand;
    let radius = select(frame.radius, 0.25 * frame.radius, in_hand);
    let pixel = vec2<f32>(ambient_sample_pixel(texel, frame)) + 0.5;
    let point = point_at(pixel, depth.y);
    let dx = derivative(vec2<i32>(pixel), vec2(1, 0), depth.y, point);
    let dy = derivative(vec2<i32>(pixel), vec2(0, 1), depth.y, point);
    let right = point_at(pixel + vec2(1.0, 0.0), depth.y) - point;
    let down = point_at(pixel + vec2(0.0, 1.0), depth.y) - point;
    let normal = normalize(cross(dy, dx));
    let toward_eye = normalize(cross(down, right));
    // At a grazing angle a raster pixel can span much more surface than
    // view-plane width. A half-resolution texel reaches one raster pixel
    // from its centre. For small projected contacts, test distance from
    // the closest point along that footprint and cap extreme slopes.
    let footprint_axis = select(dx, dy, dot(dy, dy) > dot(dx, dx));
    let perspective_size = max(length(right), length(down));
    // Once the radius spans less than a half-resolution texel, there is no
    // reliable contact sample. Fade before that limit so smooth distant
    // terrain does not acquire a line as it moves through the sampling grid.
    let resolved_radius = 1.0 - smoothstep(radius / 5.0, radius / 2.0, perspective_size);
    if resolved_radius == 0.0 {
        store_contact(texel, vec4(1.0, depth.y, oct_encode(normal)));
        return;
    }
    let undersampled = smoothstep(radius / 18.0, radius / 8.0, perspective_size);
    let footprint_size = length(footprint_axis);
    let footprint = footprint_axis / max(footprint_size, 1e-5);
    let reach = min(6.0 * radius, footprint_size) * undersampled;
    // A reconstructed tangent is least reliable at a grazing angle. Use
    // the local sightline, which is oblique to the view axis at the edges.
    let incidence = dot(normal, normalize(-point));
    let grazing = 1.0 - smoothstep(0.1, 0.5, incidence);
    let bias_angle = mix(0.08 + 0.16 * grazing, 0.035, undersampled);
    let bias_metres = mix(0.015, 0.0125, undersampled) * radius;

    let slices = array(2u, 3u, 4u)[frame.quality];
    let steps = array(4u, 5u, 6u)[frame.quality];
    let seed = fract(f32(id.x) * 0.75487766 + f32(id.y) * 0.56984029 + f32(frame.phase % 32u) * 0.61803399);
    var obscurance = 0.0;
    var open = 0.0;
    for (var slice = 0u; slice < slices; slice++) {
        let theta = PI * (f32(slice) + seed) / f32(slices);
        let direction = vec2(cos(theta), sin(theta));
        let tangent_step = direction.x * right + direction.y * down;
        let max_step = min(96.0, radius / max(1e-5, length(tangent_step)));
        let tangent = normalize(tangent_step);
        // What the slice counts for were it all covered: as much of the normal as lies in it.
        open += mix(length(vec2(dot(normal, tangent), dot(normal, toward_eye))), 1.0, undersampled);
        for (var side = -1; side <= 1; side += 2) {
            let along = tangent * f32(side);
            let plane_normal = clamp(dot(normal, along), -1.0, 1.0);
            let facing = clamp(dot(normal, toward_eye), -1.0, 1.0);
            var covered = 0u;
            var slice_occlusion = 0.0;
            // The steps take every place between them in turn, or a foot that rises from the ground a
            // few centimetres past one of them casts no shade there.
            let start = fract(f32(id.x) * 0.56984029 + f32(id.y) * 0.75487766
                + f32(frame.phase % 32u) * 0.75487766 + f32(slice) * 0.56984029 + f32(side) * 0.19);
            for (var step = 0u; step < steps; step++) {
                let offset = (f32(step) + start) / f32(steps);
                let distance = max(1.0, max_step * offset * offset);
                let sample_pixel = pixel + direction * (distance * f32(side));
                if any(sample_pixel < vec2(0.0)) || any(sample_pixel >= vec2<f32>(frame.extent)) { continue; }
                let level = min(i32(textureNumLevels(linear_depth)) - 1, i32(clamp(floor(log2(distance)) - 3.0, 0.0, 2.0)));
                let sample_texel = clamp(vec2<i32>(sample_pixel) >> vec2<u32>(u32(level + 1)),
                    vec2(0), vec2<i32>(min(textureDimensions(linear_depth, level), max(vec2(1u), extent >> vec2<u32>(u32(level))))) - 1);
                var sample = textureLoad(linear_depth, sample_texel, level);
                if distance < 4.0 {
                    // A distant contact spans only a few raster pixels. The
                    // half-resolution representative can miss its silhouette
                    // completely, so use the original depth for short taps.
                    let at = vec2<i32>(sample_pixel);
                    if all(at == vec2<i32>(pixel)) { continue; }
                    sample = vec4(0.0, textureLoad(device_depth, at, 0), vec2<f32>(at) + 0.5);
                } else if level == 0 && all(sample_texel == texel) {
                    continue;
                }
                if sample.y == 0.0 { continue; }
                // Reconstruct the texel that supplied the depth. A min-depth
                // mip interpreted at the requested tap would bend flat slopes.
                let found = point_at(sample.zw, sample.y);
                if (length(found) < frame.hand) != in_hand { continue; }
                let centre_delta = found - point;
                let delta = centre_delta - footprint * clamp(dot(centre_delta, footprint), -reach, reach);
                let span = length(delta);
                let height = dot(normal, delta);
                let receiver_bias = max(bias_angle * span, bias_metres);
                let falloff = (1.0 - smoothstep(mix(0.2, 0.4, undersampled) * radius, radius, span))
                    * smoothstep(receiver_bias, 2.0 * receiver_bias, height);
                if falloff == 0.0 { continue; }
                let opposite = max(1e-5, dot(delta, along));
                let elevation = dot(delta, toward_eye);
                let back = elevation - min(0.2, radius * 0.2);
                let front_angle = atan2(elevation, opposite);
                let back_angle = atan2(back, opposite);
                let mask = sectors((back_angle + HALF_PI) * (16.0 / PI), (front_angle + HALF_PI) * (16.0 / PI));
                // The middle of what the sample covers stands for all of it.
                let middle = 0.5 * (front_angle + back_angle);
                let slice_cosine = plane_normal * cos(middle) + facing * sin(middle);
                let cosine = max(0.0, mix(slice_cosine, height / max(span, 1e-5), undersampled));
                sample_contact(sample.zw, centre_delta, falloff, cosine, mask & ~covered);
                slice_occlusion += falloff * cosine * f32(countOneBits(mask & ~covered));
                covered |= mask;
            }
            obscurance += slice_occlusion;
        }
    }
    let edge_distance = min(min(pixel.x, pixel.y), min(f32(frame.extent.x) - pixel.x, f32(frame.extent.y) - pixel.y));
    // What the rays of a path tracer find by a standing figure, a box and a wall, to a few hundredths.
    let contact_strength = 0.12 * (1.0 + 1.5 * undersampled);
    // Fade the closest grazing receivers, where a facet crossing at the
    // silhouette can dominate a depth-derived tangent. Distant contacts
    // already account for the receiver's extended raster footprint.
    let reliable_tangent = max(smoothstep(0.09, 0.18, incidence),
        smoothstep(radius / 64.0, radius / 24.0, perspective_size));
    let visibility = 1.0 - min(0.92, contact_strength * obscurance / max(open, 1e-3))
        * reliable_tangent * resolved_radius * smoothstep(0.0, 16.0, edge_distance);
    store_contact(texel, vec4(visibility, depth.y, oct_encode(normal)));
}

@compute @workgroup_size(8, 8)
fn resolve(@builtin(global_invocation_id) id: vec3<u32>) {
    let extent = ambient_extent(frame);
    if any(id.xy >= extent) { return; }
    let texel = vec2<i32>(id.xy);
    let centre = textureLoad(geometry, texel, 0);
    if centre.y == 0.0 {
        textureStore(history_out, texel, vec4(1.0, 0.0, 0.0, 0.0));
        return;
    }
    let raster_pixel = ambient_sample_pixel(texel, frame);
    let pixel = vec2<f32>(raster_pixel) + 0.5;
    let point = point_at(pixel, centre.y);
    let normal = oct_decode(centre.zw);
    var minimum = centre.x;
    var maximum = centre.x;
    var sum = centre.x;
    var total = 1.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if x == 0 && y == 0 { continue; }
            let at = texel + vec2(x, y);
            if !ambient_in_bounds(at, extent) { continue; }
            let tap = textureLoad(geometry, at, 0);
            if tap.y <= 0.0 { continue; }
            let d = point_at(vec2<f32>(ambient_sample_pixel(at, frame)) + 0.5, tap.y) - point;
            let across = abs(dot(normal, d));
            let alignment = smoothstep(0.7, 0.95, dot(normal, oct_decode(tap.zw)));
            let weight = alignment * (1.0 - smoothstep(0.035, 0.2, across / max(1e-5, length(d))));
            if weight < 0.01 { continue; }
            minimum = min(minimum, tap.x);
            maximum = max(maximum, tap.x);
            sum += tap.x * weight;
            total += weight;
        }
    }
    var result = sum / total;
    if frame.valid != 0u {
        let previous = frame.previous * vec4(point + frame.camera.xyz, 1.0);
        let motion_at = textureLoad(motion, raster_pixel, 0).xy;
        let previous_pixel = ambient_previous_pixel(pixel, motion_at, frame);
        let previous_extent = (frame.written_extent + 1u) / 2u;
        let index = (previous_pixel - 1.5) / 2.0;
        let first = vec2<i32>(floor(index));
        let fraction = fract(index);
        var history = 0.0;
        var weights = 0.0;
        if previous.w > 0.0 {
            for (var y = 0; y <= 1; y++) {
                for (var x = 0; x <= 1; x++) {
                    let at = first + vec2(x, y);
                    if !ambient_in_bounds(at, previous_extent) { continue; }
                    let tap = textureLoad(previous_history, at, 0).xy;
                    let spatial = mix(1.0 - fraction, fraction, vec2<f32>(f32(x), f32(y)));
                    let weight = spatial.x * spatial.y * ambient_depth_weight(tap.y, previous.z / previous.w);
                    history += tap.x * weight;
                    weights += weight;
                }
            }
        }
        if weights > 0.001 {
            let old = clamp(history / weights, minimum, maximum);
            result = mix(old, result, 2.0 / f32(frame.settle + 1u));
        }
    }
    textureStore(history_out, texel, vec4(result, centre.y, 0.0, 0.0));
}
