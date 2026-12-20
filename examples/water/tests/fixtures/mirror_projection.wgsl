struct Readback {
    texel: vec2<i32>,
    colour_address: vec2<f32>,
    bank: vec2<f32>,
    beyond: vec2<f32>,
}

@group(0) @binding(0) var<uniform> record: SecondaryViewRecord;
@group(0) @binding(1) var<storage, read> points: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> readback: array<Readback>;
@group(0) @binding(3) var colour: texture_2d_array<f32>;
@group(0) @binding(4) var depth_image: texture_2d_array<f32>;
@group(0) @binding(5) var linear: sampler;
@group(0) @binding(6) var<storage, read_write> bank_case: u32;
@group(0) @binding(7) var colour_seed: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(8) var depth_seed: texture_storage_2d_array<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn seed(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= textureDimensions(colour_seed)) { return; }
    textureStore(colour_seed, id.xy, id.z, vec4(vec2<f32>(id.xy % 8u), 0.0, 1.0));
    textureStore(depth_seed, id.xy, id.z, vec4(0.0));
}

@compute @workgroup_size(1)
fn place_bank() {
    bank_case = 0xffffffffu;
    for (var i = 0u; i < arrayLength(&points); i++) {
        let flat = points[i].xyz;
        let pixel = mirror_uv(record, flat) * record.extent.xy;
        let edge = record.extent.xy - 0.5;
        let center = clamp(pixel, vec2(0.5), edge);
        let above = mirror_uv(record, flat + vec3(0.0, 0.25, 0.0)) * record.extent.xy - pixel;
        // Place one lit sliver on the old grazing search's outer path.
        let step = 1.25 * normalize(above);
        for (var distance_in_steps = 2.0; distance_in_steps <= 3.0; distance_in_steps += 1.0) {
            let trap = vec2<i32>(clamp(center + distance_in_steps * step, vec2(0.5), edge));
            if all(abs(trap - vec2<i32>(center)) <= vec2(1)) { continue; }
            let ray_uv = (vec2<f32>(trap) + 0.5) / record.extent.xy;
            let near = record.inverse_view_proj * vec4(ray_uv * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 1.0, 1.0);
            let ray = near.xyz / near.w - record.camera.xyz;
            if ray.y <= 0.0 { continue; }
            let closest = dot(flat - record.camera.xyz, ray) / dot(ray, ray);
            let above_plane = (flat.y + 0.02 - record.camera.y) / ray.y;
            let hit = record.camera.xyz + ray * max(closest, above_plane);
            let clip = record.view_proj * vec4(hit, 1.0);
            let sight = distance(flat, record.camera.xyz);
            let span = sight / record.extent.y;
            let grazing = abs(flat.y - record.camera.y) / max(sight, 0.05);
            let radius = clamp(3.4 * span / max(0.025, grazing), 0.35, 9.0);
            if distance(hit, flat) >= 0.78 * radius || hit.y - flat.y >= max(0.10, 7.0 * span) { continue; }
            textureStore(colour_seed, trap, 1, vec4(vec2<f32>(trap % 8), 1.0, 1.0));
            textureStore(depth_seed, trap, 1, vec4(clip.z / clip.w));
            bank_case = i;
            return;
        }
    }
}

@compute @workgroup_size(32)
fn project(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&points) { return; }
    let flat = points[id.x].xyz;
    let uv = mirror_uv(record, flat);
    let texel = mirror_texel(uv, record.extent.xy);
    let pixel = uv * record.extent.xy;
    let sampled = mirror_sharp(record, colour, depth_image, linear, 0, flat, pixel, 0.02);
    var bank = vec2(-1.0);
    if id.x == bank_case {
        let shallow = mirror_sharp(record, colour, depth_image, linear, 1, flat, pixel, 0.02);
        bank = vec2(shallow.b, distance(shallow.rg, sampled.rg));
    }
    // Give the reflected ray a resolved tilt away from the plane.
    // Sky has no depth, but its source may include reflected mist.
    let ray = normalize(flat - record.camera.xyz) + vec3(0.06, 0.016, 0.0);
    let far = mirror_reproject(record, flat, ray, texel, 0.0);
    let beyond = mirror_clip_uv(far.clip) * record.extent.xy;
    readback[id.x] = Readback(texel, sampled.rg, bank, beyond);
}
