struct FrontParams {
    origin: vec4<f32>,    // xyz world origin, relative simulation phase
    direction: vec4<f32>, // normal in XZ, visible layer step, overlay step
    minimum: vec4<f32>,   // xyz minimum of grid in moving frame, source enable
    span: vec4<f32>,      // xyz metric span, camera far distance for sky
    sun: vec4<f32>,       // unit direction to sun, in moving frame, then usable daylight
    receiver: vec4<f32>,  // XZ ground texture minimum, span and mapping plane
    detail: vec4<f32>,    // erosion flow, detail strength
    outflow: vec4<f32>,   // weighted stretch axis and relative ice travel
    phases: vec4<f32>,    // rain drift XZ, inverse fall height, ice lower bound
}
struct SourceParcel {
    centre: vec4<f32>,
    inverse: vec4<f32>,
    composition: vec4<f32>,
    drift: vec4<f32>,   // falling drop travel in XZ and inverse fall height
}
fn frontal_direction(p: vec3<f32>, field: FrontParams) -> vec3<f32> {
    let n=field.direction.xy;
    return vec3(dot(p.xz,vec2(n.y,-n.x)),p.y,dot(p.xz,n));
}
fn frontal_position(p: vec3<f32>, field: FrontParams) -> vec3<f32> {
    return frontal_direction(p - field.origin.xyz, field);
}
fn frontal_uv(p: vec3<f32>, field: FrontParams) -> vec3<f32> {
    return (p-field.minimum.xyz)/field.span.xyz;
}
fn front_interval(origin: vec3<f32>, ray: vec3<f32>, field: FrontParams) -> vec2<f32> {
    // Limit a parallel ray's reciprocal without a NaN on a box face.
    let inv=select(vec3(-1.0),vec3(1.0),ray>=vec3(0.0))/max(abs(ray),vec3(1e-7));
    let a=(field.minimum.xyz-origin)*inv;
    let b=(field.minimum.xyz+field.span.xyz-origin)*inv;
    let enter=min(a,b);
    let leave=max(a,b);
    return vec2(max(0.0,max(enter.x,max(enter.y,enter.z))),min(field.span.w,min(leave.x,min(leave.y,leave.z))));
}

// The same wind moves the ice lobe and combs its filaments. Projecting
// onto the weighted axis scales only the along-wind coordinate.
fn ice_coordinates(point: vec3<f32>, field: FrontParams) -> vec3<f32> {
    let wind=field.outflow.xy;
    let air=point.xz-field.outflow.zw;
    let fibres=air-wind*dot(air,wind);
    return vec3(fibres.x,point.y*1.65,fibres.y);
}

// Advection in the local frame. Shear varies across the column. Vertical
// displacement must be a translation, otherwise the texture flattens out
// when integrated ascent reaches the height of the cloud.
fn advect_billows(point: vec3<f32>, field: FrontParams) -> vec3<f32> {
    let fraction=smoothstep(0.0,field.span.y,point.y);
    return point-field.detail.xyz*vec3(fraction,1.0,fraction);
}
