struct Atmosphere {
    inverse_view_projection: mat4x4<f32>,
    camera_altitude: vec4<f32>,
    sun_lux: vec4<f32>,
    colour_brightness: vec4<f32>, // The Sun's colour, then how much brighter the sky is drawn.
    sky_mapping: vec4<f32>, // Horizon mu/elevation, sky/ground angular spans.
    ground: vec4<f32>, // Reflectance over the 10% planet's, less one; then its luminance, below zero for an open sky.
}
// How many times as bright as it is the camera sees a part of the sky, in the sky itself, in a mirror
// and in the haze before things. `sky` is its light for each unit of the Sun's. A part that
// outshines sunlit ground keeps more of its own brightness, or the glow round the Sun would spread.
fn seen_brightness(air: Atmosphere, sky: vec3<f32>) -> f32 {
    let level = dot(sky,vec3(0.2126,0.7152,0.0722))/0.15;
    return 1.0+air.colour_brightness.a/(1.0+level*level);
}
