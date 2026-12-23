// The standard response: middle grey near sRGB 118, a sunlit white near 235, contrast between
// them, and a shoulder that rolls off to the display's own limit. Shadows more than about three
// stops below grey keep the exposed scene value, so night stays as dark as the meter made it.
// Display headroom reaches the shoulder only: up to a stop and a half above grey, every display
// shows the same picture. The filmic response's gamut fit keeps hue at a constant luminance.
const STANDARD_GREY_LIFT: f32 = 1.036;
const STANDARD_SHOULDER: f32 = 0.64;
// The share of the display's range the shoulder approaches. The rest is spread over the stops
// between a bright cloud and the Sun, which would otherwise be one flat white.
const STANDARD_SURFACES: f32 = 0.95;

fn standard_level(stops: f32, headroom: f32) -> f32 {
    let grey = ZONE_REFERENCE;
    // Past the shoulder's reach a few more stops change nothing; the limit keeps squares finite.
    let relative = exp2(min(stops, 30.0));
    let square = relative * relative;
    let contrast = grey * relative * (1.0 + STANDARD_GREY_LIFT * square / (square + 1.0));
    if contrast <= STANDARD_SHOULDER { return contrast; }
    let range = STANDARD_SURFACES * headroom - STANDARD_SHOULDER;
    let over = contrast - STANDARD_SHOULDER;
    return STANDARD_SHOULDER + range * (over / (over + range))
        + (1.0 - STANDARD_SURFACES) * headroom * smoothstep(3.0, 20.0, stops);
}

fn standard(stored: vec3<f32>, storage_inverse_gain: f32, headroom: f32) -> vec3<f32> {
    let luminance = dot(stored, REC709_LUMA);
    if luminance <= 0.0 { return vec3(0.0); }
    let stops = exposed_stops(luminance, storage_inverse_gain);
    // Below this the contrast term is under a thousandth; the ratio itself may underflow.
    if stops <= -5.0 { return stored / storage_inverse_gain; }
    return fit_gamut(stored, luminance, standard_level(stops, headroom), stops, headroom);
}
