// Read-only environment operations. Inputs and outputs use physical scene units.
@group(0) @binding(1) var surface_transmittance: texture_2d<f32>;
@group(0) @binding(2) var aerial_sampler: sampler;
@group(0) @binding(3) var<uniform> environment_light: EnvironmentLight;
@group(0) @binding(4) var environment_sky: texture_2d<f32>;
@group(0) @binding(5) var aerial_scatter: texture_2d_array<f32>;
@group(0) @binding(6) var aerial_transmittance: texture_2d_array<f32>;
@group(0) @binding(7) var sky_reflection: texture_cube<f32>;
@group(0) @binding(8) var sky_dfg: texture_2d<f32>;
@group(0) @binding(9) var sky_reflection_sampler: sampler;
@group(0) @binding(10) var<uniform> environment_exposure: vec4<f32>;
@group(0) @binding(11) var<uniform> environment_directional: DirectionalLight;

fn environment_sun_direction() -> vec3<f32> {
    return environment_directional.direction_to_light.xyz;
}

// This scale is applied once by the caller after lighting and aerial composition.
fn environment_storage_scale() -> f32 { return environment_exposure.x; }

fn environment_clear_sky_texel(direction: vec3<f32>) -> vec4<f32> {
    let size=vec2<f32>(textureDimensions(environment_sky));
    let uv=clamp(sky_uv(normalize(direction),atmosphere.sun_lux.xyz),0.5/size,1.0-0.5/size);
    return textureSampleLevel(environment_sky,aerial_sampler,uv,0.0);
}

fn environment_clear_sky_radiance(direction: vec3<f32>) -> vec3<f32> {
    let encoded=environment_clear_sky_texel(direction);
    return decode_sky_light(encoded,atmosphere.sun_lux.w*atmosphere.colour_brightness.rgb*seen_brightness(atmosphere,encoded.rgb/SKY_LUT_GAIN));
}

// The light the clear sky gives, which is less than it is drawn with.
fn environment_clear_sky_light(direction: vec3<f32>) -> vec3<f32> {
    return decode_sky_light(environment_clear_sky_texel(direction),atmosphere.sun_lux.w*atmosphere.colour_brightness.rgb);
}

fn environment_diffuse(normal: vec3<f32>) -> vec3<f32> {
    return max(evaluate_sky_diffuse(environment_light.sky_diffuse,normalize(normal)),vec3(0.0));
}

struct EnvironmentAerial {
    transmission: vec3<f32>,
    scatter: vec3<f32>,
}

// A known ground hit uses the finite volume, even where an infinite
// planar mesh grazes the sky above the spherical planet's horizon.
fn environment_aerial_volume(world_point: vec3<f32>, uv: vec2<f32>) -> EnvironmentAerial {
    let sample=aerial_sample(length(world_point-atmosphere.camera_altitude.xyz),clamp(uv,vec2(0.0),vec2(1.0)));
    return EnvironmentAerial(sample.transmission,aerial_radiance(sample.scatter.rgb)+vec3(sample.night));
}
