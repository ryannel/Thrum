struct CloudParams {
    weather:array<vec4<f32>,4>, physical:vec4<f32>, erosion:vec4<f32>, scattering:vec4<f32>,
    drift:vec4<f32>, heights:vec4<f32>, light_samples:u32, sun_angular_radius:f32, render_extent:vec2<u32>,
    temporal:vec4<u32>, noise:vec4<f32>, bank_noise:vec4<f32>, density_profile:vec2<f32>,
    // Whether each pixel has its own stop, and whether ground condensate lies before it.
    per_pixel_stops:u32, ground_stops:u32,
    active_extent:vec2<u32>, sample_cap:u32, field_overlay:u32,
    inverse_raster:mat4x4<f32>, previous_raster:mat4x4<f32>,
    volume:vec4<f32>, puff_noise:vec4<f32>,
    previous_camera:vec4<f32>, look:vec4<f32>,
    // The high ice's optical depth, and how far the wind has carried it in x and z.
    high:vec4<f32>,
    // Where a thunderhead stands in the world in x and z, the deck's light it takes there as a share
    // of what it leaves, and one over the square of the metres at which that is half.
    tower:vec4<f32>,
}
