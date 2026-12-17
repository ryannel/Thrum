// Eye-local representation of an open-air shaft. Light is evaluated
// once in the trace and shared by all the drops within eight metres.
struct ShowerLight {
    sky: vec4<f32>,
    beam: vec4<f32>,
}

const NEAR_FADE=vec2(0.6,1.8);
const FAR_FADE=vec2(6.0,8.0);

// Integral from the eye to r of smoothstep(ab.x, ab.y, distance).
fn fade_length(ab:vec2<f32>, r:f32)->f32{
    let t=clamp((r-ab.x)/(ab.y-ab.x),0.0,1.0);
    return max(0.0,r-ab.y)+(ab.y-ab.x)*t*t*t*(1.0-0.5*t);
}

fn resolved_length(r:f32)->f32{
    let end=min(r,FAR_FADE.y);
    return fade_length(NEAR_FADE,end)-fade_length(FAR_FADE,end);
}
