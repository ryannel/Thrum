// One view of a plant, from its model in its own materials, after bend.wgsl and views.wgsl.

struct WoodMaterial {
    base: vec4<f32>,
    emissive_cutoff: vec4<f32>,
    surface: vec4<f32>,
    flags: vec4<u32>,
    texture_layers: vec4<u32>,
    transmission: vec4<f32>,
}
@group(0) @binding(0) var<storage, read> materials: array<WoodMaterial>;
@group(0) @binding(1) var base_textures: texture_2d_array<f32>;
@group(0) @binding(5) var material_sampler: sampler;

override wood_cutout: bool = false;
override wood_two_sided: bool = false;

struct WoodPicture {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    // Across the view, up it and towards the eye.
    @location(1) normal: vec3<f32>,
    @location(2) near: f32,
}

fn wood_octahedral(e: vec2<f32>) -> vec3<f32> {
    var n = vec3(e, 1.0 - abs(e.x) - abs(e.y));
    let t = max(-n.z, 0.0);
    n.x += select(t, -t, n.x >= 0.0);
    n.y += select(t, -t, n.y >= 0.0);
    return normalize(n);
}

@vertex fn wood_bake_vertex(@builtin(instance_index) index: u32, @location(0) position: vec3<f32>,
                            @location(1) normal: vec2<f32>, @location(2) uv: vec2<f32>,
                            @location(3) own_x: vec4<f32>, @location(4) own_y: vec4<f32>,
                            @location(5) own_z: vec4<f32>, @location(6) size: vec4<f32>) -> WoodPicture {
    let side = u32(WOOD_VIEWS);
    let one = wood_view(vec2(f32(index % side), f32(index / side)));
    let point = vec4(position, 1.0);
    let at = vec3(dot(own_x, point), dot(own_y, point), dot(own_z, point)) - wood_middle(size);
    let reach = wood_reach(size, one.toward);
    let n = wood_octahedral(normal);
    let a = cross(own_y.xyz, own_z.xyz);
    let b = cross(own_z.xyz, own_x.xyz);
    let c = cross(own_x.xyz, own_y.xyz);
    let mirror = select(-1.0, 1.0, dot(own_x.xyz, a) >= 0.0);
    let faces = vec3(dot(a, n), dot(b, n), dot(c, n)) * mirror;
    var output: WoodPicture;
    output.near = clamp(0.5 + 0.5 * dot(at, one.toward) / reach.z, 0.0, 1.0);
    output.position = vec4(dot(at, one.right) / reach.x, dot(at, one.up) / reach.y, output.near, 1.0);
    output.uv = uv;
    output.normal = vec3(dot(faces, one.right), dot(faces, one.up), dot(faces, one.toward));
    return output;
}

struct WoodTexel {
    @location(0) colour: vec4<f32>,
    @location(1) shape: vec4<f32>,
}

@fragment fn wood_bake(input: WoodPicture, @builtin(front_facing) front_facing: bool) -> WoodTexel {
    let material = materials[0];
    let texel = textureSample(base_textures, material_sampler, input.uv, i32(material.texture_layers.x));
    if wood_cutout && texel.a * material.base.a < material.emissive_cutoff.w { discard; }
    var normal = normalize(input.normal);
    if wood_two_sided && !front_facing { normal = -normal; }
    let colour = clamp(texel.rgb * material.base.rgb, vec3(0.0), vec3(1.0));
    let leaf = select(0.0, 1.0, wood_cutout && wood_two_sided);
    return WoodTexel(vec4(sqrt(colour), 1.0), vec4(normal.xy * 0.5 + 0.5, input.near, leaf));
}
