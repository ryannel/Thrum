// A model's own glTF material, read into the record and normal the scene's shared shading takes.
// The tangent frame comes from how position and texture coordinates change across the screen, so
// cooked geometry carries no tangents.

// Texels below the record's cutoff are absent.
override model_cutout: bool = false;

struct ModelSurface {
    material: MaterialRecord,
    normal: vec3<f32>,
}

// The mapped normal about the unit normal `n`, given the tilt along +U and towards smaller V.
fn model_mapped_normal(n: vec3<f32>, across: vec3<f32>, down: vec3<f32>,
                       uv_across: vec2<f32>, uv_down: vec2<f32>, tilt: vec3<f32>) -> vec3<f32> {
    // The surface gradients of U and V: vectors in the tangent plane whose dot product with a
    // step along the surface is the change of the coordinate. Both share a positive scale that
    // the normalized directions below drop.
    let turn = sign(dot(across, cross(down, n)));
    let along = cross(down, n) * turn;
    let against = cross(n, across) * turn;
    let grad_u = along * uv_across.x + against * uv_down.x;
    let grad_v = along * uv_across.y + against * uv_down.y;
    // A mirrored layout turns U and V the other way round the normal.
    let handed = sign(dot(cross(grad_u, grad_v), n));
    let tangent = cross(grad_v, n) * handed;
    let size = dot(tangent, tangent);
    if handed == 0.0 || !(size > 0.0) { return n; }
    let right = tangent * inverseSqrt(size);
    let up = cross(n, right) * -handed;
    return normalize(right * tilt.x + up * tilt.y + n * tilt.z);
}

fn model_surface(input: VertexOutput) -> ModelSurface {
    var material = read_surface_material(input);
    let across = dpdx(input.world_position);
    let down = dpdy(input.world_position);
    let uv_across = dpdx(input.uv);
    let uv_down = dpdy(input.uv);
    let orm = textureSampleBias(orm_textures, material_sampler, input.uv,
        i32(material.texture_layers.z), view.mip_bias);
    if model_cutout {
        let alpha = textureSampleBias(base_textures, material_sampler, input.uv,
            i32(material.texture_layers.x), view.mip_bias).a;
        if alpha * material.base.a < material.emissive_cutoff.w { discard; }
    }
    var normal = normalize(input.normal);
    var roughness = material.surface.y * orm.g;
    let relief = material.surface.w;
    if relief != 0.0 {
        let footprint = exp2(view.mip_bias);
        let texel = textureSampleGrad(normal_textures, material_sampler, input.uv,
            i32(material.texture_layers.y), uv_across * footprint, uv_down * footprint);
        // Code 128 is zero, so a flat texel leaves the normal exactly alone.
        let stored = (texel.xyz - vec3(128.0 / 255.0)) * (255.0 / 127.0);
        normal = model_mapped_normal(normal, across, down, uv_across, uv_down,
            vec3(stored.xy * relief, max(stored.z, 0.001)));
        // Alpha falls from one by the GGX width of the tilt this mip has averaged away.
        let alpha = roughness * roughness;
        let lost = (1.0 - texel.a) * relief;
        roughness = sqrt(sqrt(min(alpha * alpha + lost * lost, 1.0)));
    }
    material.surface.y = roughness;
    material.surface.z *= orm.b;
    // The texture's roughness and metalness are already in the record.
    material.flags.x |= 1u;
    // glTF states emission relative to the display: 1 is the luminance this exposure shows as
    // white, day or night.
    material.emissive_cutoff = vec4(material.emissive_cutoff.rgb * scene_exposure.y,
        material.emissive_cutoff.w);
    return ModelSurface(material, normal);
}

fn shade_model(input: VertexOutput, receiver: ShadowReceiver, front_facing: bool,
               shadowed: bool) -> vec4<f32> {
    let surface = model_surface(input);
    return shade_material(input, receiver, front_facing, shadowed, surface.material,
        surface.normal);
}
