// For a submerged waterplane evolve H = eta + P / (density * restoring).
// The source in H is the material derivative of pressure. An endpoint
// contributes to the interval on either side. Its spatial transform is
// independent of depth and current, its time response is not.
fn response(age: f32, projected: vec2<f32>, travel: f32,
            omega: f32, restoring: f32, angle: f32) -> vec4<f32> {
    let half_phase = 0.5 * angle / step.ticks;
    let interval = select(1.0, sin(half_phase)/max(1e-6,half_phase),half_phase>1e-6);
    let centre = age * (angle / step.ticks);
    let u = centre + half_phase;
    let v = centre - half_phase;
    let left = select(vec2(0.0),vec2(cos(u),sin(u)),age < step.ticks);
    let right = select(vec2(0.0),vec2(cos(v),sin(v)),age > 0.0);
    let factor = (left-right) * vec2(1.0/restoring, -1.0/max(omega,1e-6));
    let phi = travel * (age / step.ticks);
    let p = interval * (cos(phi)*projected + sin(phi)*vec2(-projected.y,projected.x));
    return vec4(factor.x*p,factor.y*p);
}

@compute @workgroup_size(64)
fn advance(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let index = invocation.x;
    let bin = vec2<i32>(i32(index % WAKE_SIDE), i32(index / WAKE_SIDE));
    let signed = select(bin, bin - vec2(i32(WAKE_SIDE)), bin >= vec2(i32(WAKE_SIDE / 2u)));
    let grid_k = vec2<f32>(signed) * (TAU / f32(WAKE_SIDE));
    let k = grid_k / step.metres;
    let magnitude = length(k);
    let divider = TAU / WAKE_DIVIDER_METRES;
    let short = smoothstep(0.8 * divider, 1.2 * divider, magnitude);
