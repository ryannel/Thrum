@group(3) @binding(0) var land_previous: texture_2d_array<f32>;
@group(3) @binding(1) var land_previous_front: texture_2d_array<f32>;
@group(3) @binding(2) var<storage, read> land_previous_scale: f32;
struct CloudRejectedBlocks {
    count: atomic<u32>,
    blocks: array<u32>,
}
@group(3) @binding(3) var<storage, read_write> land_rejected: CloudRejectedBlocks;

// Between its refreshes a land or mixed block keeps the transport at each of
// its surface stops. Every receiving pixel reprojects its current surface point
// (or, for sky, its direction) into the retained frame and searches the
// retained pixel it lands on and that pixel's eight neighbours. Projection
// jitter moves a pixel up to one retained pixel, so at a silhouette the nearest
// retained pixel can belong to the other surface while a neighbour holds the
// same one. A land pixel takes the neighbour whose stop is nearest its distance
// from the retained camera, within 4%; a sky pixel takes the nearest retained
// sky sample. A disocclusion or a depth change finds no match. Each stop must be
// younger than one refresh cycle. One rejected stop traces the whole block out
// of turn.

const LAND_CARRY_NEIGHBOURS = array<vec2<i32>, 9>(
    vec2(0, 0), vec2(1, 0), vec2(-1, 0), vec2(0, 1), vec2(0, -1),
    vec2(1, 1), vec2(-1, 1), vec2(1, -1), vec2(-1, -1));

// Returns whether the block was written.
fn cloud_land_carry(texel: vec2<u32>, depths: vec4<f32>, distances: vec4<f32>,
                    camera: vec3<f32>) -> bool {
    let size = vec2<i32>(cloud.active_extent);
    let render = vec2<f32>(cloud.render_extent);
    let last = vec2<i32>(cloud.render_extent) - 1;
    let age_limit = f32(cloud.temporal.z * cloud.temporal.z - 1u);
    let rescale = environment_storage_scale() / max(land_previous_scale, 1e-30);
    var values: array<vec4<f32>, 4>;
    var fronts: array<vec4<f32>, 4>;
    for (var slot = 0u; slot < 4u; slot++) {
        let pixel = min(texel * 2u + cloud_stop_offset(slot), cloud.render_extent - 1u);
        let ndc = (vec2<f32>(pixel) + 0.5) / render * vec2(2.0, -2.0) + vec2(-1.0, 1.0);
        let land = depths[slot] > 0.0;
        let hit = cloud.inverse_raster * vec4(ndc, depths[slot], 1.0);
        var point = vec4(hit.xyz / hit.w, 1.0);
        if !land { point = vec4(normalize(point.xyz - camera), 0.0); }
        let clip = cloud.previous_raster * point;
        if clip.w <= 0.0 { return false; }
        let old_uv = clip.xy / clip.w * vec2(0.5, -0.5) + 0.5;
        if any(old_uv < vec2(0.0)) || any(old_uv >= vec2(1.0)) { return false; }
        let centre = vec2<i32>(old_uv * render);
        let expected = length(point.xyz - cloud.previous_camera.xyz) * 0.001;
        let tolerance = max(0.0005, 0.04 * expected);
        var error = 1e20;
        var found_texel = vec2(0);
        var found_slot = 0;
        var found_age = 0.0;
        var found_front = vec4(0.0);
        for (var n = 0; n < 9; n++) {
            let old_pixel = centre + LAND_CARRY_NEIGHBOURS[n];
            if any(old_pixel < vec2(0)) || any(old_pixel > last) { continue; }
            let old_texel = min(old_pixel / 2, size - 1);
            let first = textureLoad(land_previous_front, old_texel, 0, 0);
            var old_slot = cloud_stop_slot(vec2<u32>(old_pixel));
            var candidate = first;
            var age = 0.0;
            if first.w < 0.0 {
                // An all-sky block keeps one whole-ray sample, its age below zero.
                if land { continue; }
                old_slot = 0;
                age = -1.0 - first.w;
            } else {
                candidate = textureLoad(land_previous_front, old_texel, old_slot, 0);
                // A negative front marks a block that took identity without a march.
                if candidate.x < 0.0 { continue; }
                if land != (candidate.w > 0.0) { continue; }
                age = floor(max(candidate.z, 0.0));
            }
            if age >= age_limit { continue; }
            // Sky takes the nearest match; land the nearest distance.
            let difference = select(f32(n), abs(candidate.w - expected), land);
            if (land && difference > tolerance) || difference >= error { continue; }
            error = difference;
            found_texel = old_texel;
            found_slot = old_slot;
            found_age = age;
            found_front = candidate;
            if !land { break; }
        }
        if error >= 1e20 { return false; }
        let old = textureLoad(land_previous, found_texel, found_slot, 0);
        values[slot] = vec4(min(old.rgb * rescale, vec3(65504.0)), old.a);
        // The stop is the receiving pixel's current distance. The negative
        // third word hands the retained age to the resolve.
        fronts[slot] = vec4(found_front.xy, -1.0 - found_age, select(0.0, distances[slot] * 0.001, land));
    }
    for (var slot = 0u; slot < 4u; slot++) {
        textureStore(transport, vec2<i32>(texel), i32(slot), values[slot]);
        textureStore(front, vec2<i32>(texel), i32(slot), fronts[slot]);
    }
    return true;
}

fn cloud_land_defer(texel: vec2<u32>) {
    let index = atomicAdd(&land_rejected.count, 1u);
    land_rejected.blocks[index] = texel.x | (texel.y << 16u);
}

// A listed block by its index, or all ones past the count.
fn cloud_land_listed(index: u32) -> vec2<u32> {
    if index >= atomicLoad(&land_rejected.count) { return vec2(0xffffffffu); }
    let packed = land_rejected.blocks[index];
    return vec2(packed & 0xffffu, packed >> 16u);
}
