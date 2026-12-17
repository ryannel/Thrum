struct FrontParams {
    origin: vec4<f32>,    // xyz world origin, relative simulation phase
    direction: vec4<f32>, // normal in XZ, visible layer step, overlay step
    minimum: vec4<f32>,   // xyz minimum of grid in moving frame, source enable
    span: vec4<f32>,      // xyz metric span, camera far distance for sky
    sun: vec4<f32>,       // unit direction to sun, in moving frame, then usable daylight
    receiver: vec4<f32>,  // XZ ground texture minimum, span and mapping plane
    detail: vec4<f32>,    // erosion flow, ground rays per lit cell
    outflow: vec4<f32>,   // weighted stretch axis and relative ice travel
    phases: vec4<f32>,    // rain drift XZ, inverse fall height, ice lower bound
    air: vec4<f32>,       // local air minus line XZ, bottom and inverse depth
    upper: vec4<f32>,     // shift to cap wind frame XZ, top and depth
    lag: vec4<f32>,       // trailing ice offset XZ, peak optical depth, inverse period
    plume: vec4<f32>,     // upper supply centre XZ, inverse radius, mixing fraction
    deck: vec4<f32>, // material travel XZ, evaporation per metre, deck depth scale
    overturn: vec4<f32>,  // mixed period, deck turbulence, layer count, linear radius
    lift: vec4<f32>,      // eye in line axes, thermal travel, top of filtered rain
    occupied:array<vec4<f32>,2>, // active bank bounds, first w = path scale
    levels: vec4<f32>, // heights, or (-focus, ice base, ice top, ceiling) for a section
}
// The same sheared column is used for viewing and for attenuation of
// sunlight. Sample a crystal's release point at its earlier release time.
fn ice_interval(origin: vec3<f32>, ray: vec3<f32>, field: FrontParams, limit:f32) -> vec2<f32> {
    let inv=select(-1.0,1.0,ray.y>=0.0)/max(abs(ray.y),1e-7);
    let at=(field.upper.z-origin.y)*inv;
    let leave=(field.upper.z-field.upper.w-origin.y)*inv;
    return vec2(max(0.0,min(at,leave)),min(limit,max(at,leave)));
}
fn ice_origin(point: vec3<f32>, field: FrontParams) -> vec3<f32> {
    let f=clamp((field.upper.z-point.y)/max(1.0,field.upper.w),0.0,1.0);
    return vec3(point.xz+field.upper.xy+field.lag.xy*(f*f),f);
}
fn ice_density(source:vec3<f32>, distance:f32, width:f32, field: FrontParams,
               heads:texture_2d<f32>, filtering:sampler) -> f32 {
    let ages=textureSampleLevel(heads,filtering,source.xy*field.lag.w,0.0);
    let f=source.z;
    let age=clamp(f*4.0-0.5,0.0,3.0);
    let weights=max(vec4(0.0),1.0-abs(vec4(0.0,1.0,2.0,3.0)-age));
    let horizon=1.0-smoothstep(0.70*field.span.w,field.span.w,distance);
    // Average the parabola exactly over the step in fall fraction.
    // The second moment exceeds the squared midpoint by width²/12.
    let shape=max(0.0,f*(1.0-f)-width*width/12.0);
    let envelope=UPPER_NORMALIZATION*4.0*shape*horizon;
    let deposit=dot(ages,weights);
    if field.plume.z==0.0 {return deposit*envelope;}
    // Cirrus::concentration uses the same mean square distance
    // along the trajectory in the frame of the moisture supply.
    let radius_xy=(source.xy-field.plume.xy-f*field.lag.xy)*field.plume.z;
    let deficit=dot(radius_xy,radius_xy);
    let kf=field.lag.xy*(f*field.plume.z);
    let mean=radius_xy+kf*(0.5-f/3.0);
    let variance=dot(kf,kf)*(1.0/12.0-f/6.0+(4.0/45.0)*f*f);
    let loss=f*(dot(mean,mean)+variance);
    return max(0.0,deposit-deficit-loss)*envelope;
}

struct SourceParcel {
    centre: vec4<f32>,
    inverse: vec4<f32>,
    composition: vec4<f32>,
    drift: vec4<f32>,   // XZ travel and signed vertical scale or ice dilution
}
fn frontal_direction(p: vec3<f32>, field: FrontParams) -> vec3<f32> {
    let n=field.direction.xy;
    return vec3(dot(p.xz,vec2(n.y,-n.x)),p.y,dot(p.xz,n));
}
fn frontal_position(p: vec3<f32>, field: FrontParams) -> vec3<f32> {
    return frontal_direction(p - field.origin.xyz, field);
}
// Match Deck's world-space samples. Only extensive layers use
// rational spacing outside the central half. The final pitch
// takes the ray from its travel limit to an empty apron.
fn frontal_point(uv:vec3<f32>,field:FrontParams)->vec3<f32>{
    let p=field.minimum.xyz+field.span.xyz*uv;
    let l=field.overturn.w;
    if l<=0.0 {return p;}
    let v=(2.0*uv.xz-1.0)*l;
    let pitch=2.0*l/DECK_SIDE;
    let last=0.5*l-1.5*pitch;
    let k=1.0/last-1.0/(field.span.w-0.5*l);
    let d=max(vec2(0.0),abs(v)-0.5*l);
    let e=min(d,vec2(last));
    let delta=e/(1.0-k*e)+(d-e)*(0.5*field.span.x-field.span.w)/pitch;
    let at=v+sign(v)*(delta-d);
    return vec3(at.x,p.y,at.y);
}
fn frontal_uv(p: vec3<f32>, field: FrontParams) -> vec3<f32> {
    let uv=(p-field.minimum.xyz)/field.span.xyz;
    let l=field.overturn.w;
    if l<=0.0 {return uv;}
    let pitch=2.0*l/DECK_SIDE;
    let edge=field.span.w-0.5*l;
    let k=1.0/(0.5*l-1.5*pitch)-1.0/edge;
    let d=max(vec2(0.0),abs(p.xz)-0.5*l);
    let e=min(d,vec2(edge));
    let delta=e/(1.0+k*e)+(d-e)*pitch/(0.5*field.span.x-field.span.w);
    let at=sign(p.xz)*(min(abs(p.xz),vec2(0.5*l))+delta);
    return vec3(0.5+0.5*at.x/l,uv.y,0.5+0.5*at.y/l);
}

// The model works in heights above the local surface. On a
// long ray the surface drops away from the tangent by s²/(2R).
fn ray_bend(ray:vec3<f32>,field:FrontParams)->f32{
    return select(0.0,PLANET_BEND*dot(ray.xz,ray.xz),field.overturn.w>0.0);
}
fn along_ray(origin:vec3<f32>,ray:vec3<f32>,at:f32,bend:f32)->vec3<f32>{
    return origin+ray*at+vec3(0.0,bend*at*at,0.0);
}
fn box_interval(origin:vec3<f32>,ray:vec3<f32>,lo:vec3<f32>,hi:vec3<f32>,limit:f32) -> vec2<f32> {
    // Limit a parallel ray's reciprocal without a NaN on a box face.
    let inv=select(vec3(-1.0),vec3(1.0),ray>=vec3(0.0))/max(abs(ray),vec3(1e-7));
    let a=(lo-origin)*inv;
    let b=(hi-origin)*inv;
    let enter=min(a,b);
    let leave=max(a,b);
    return vec2(max(0.0,max(enter.x,max(enter.y,enter.z))),min(limit,min(leave.x,min(leave.y,leave.z))));
}
fn front_interval(origin: vec3<f32>, ray: vec3<f32>, field: FrontParams,limit:f32) -> vec2<f32> {
    var end=limit;
    let bend=ray_bend(ray,field);
    let h=field.minimum.y+field.span.y-origin.y;
    if bend>0.0 && ray.y>=0.0 && h>0.0 {
        // Positive root of h = slope*d + bend*d². Preserve the
        // horizontal limit, even with no rise in tangent space.
        end=min(end,2.0*h/(ray.y+sqrt(ray.y*ray.y+4.0*bend*h)));
    }
    return box_interval(origin,ray,field.minimum.xyz,field.minimum.xyz+field.span.xyz,end);
}


// The two volumes share a compute dispatch. Flatten the work after
// the last slab of the deep field into the small horizontal layer.
fn air_id(id:vec3<u32>,deep:vec3<u32>,size:vec3<u32>)->vec3<u32>{
    let linear=id.x+deep.x*(id.y+deep.y*(id.z-deep.z));
    return vec3(linear%size.x,(linear/size.x)%size.y,linear/(size.x*size.y));
}
fn air_uv(p:vec3<f32>,field:FrontParams)->vec3<f32>{
    let xz=(p.xz+field.air.xy)/field.overturn.x;
    return vec3(xz.x,(p.y-field.air.z)*field.air.w,xz.y);
}
fn air_point(uv:vec3<f32>,field:FrontParams)->vec3<f32>{
    let xz=uv.xz*field.overturn.x;
    return vec3(xz.x,field.air.z+uv.y/max(1e-8,field.air.w),xz.y);
}
fn air_segment(origin:vec3<f32>,ray:vec3<f32>,field:FrontParams,limit:f32)->vec2<f32>{
    if field.air.w==0.0 {return vec2(field.span.w,0.0);}
    let inv=select(-1.0,1.0,ray.y>=0.0)/max(abs(ray.y),1e-7);
    let at=(field.air.z-origin.y)*inv;
    let leave=(field.air.z+1.0/field.air.w-origin.y)*inv;
    return vec2(max(0.0,min(at,leave)),min(limit,max(at,leave)));
}
fn intervals(origin:vec3<f32>,ray:vec3<f32>,field:FrontParams,limit:f32)->vec4<f32>{
    var deep=front_interval(origin,ray,field,limit);
    if field.minimum.w==0.0 || deep.x>=deep.y {deep=vec2(limit,0.0);}
    // The period sets the size of the repeating lattice. A ray
    // from the datum may first meet the layer beyond one period.
    var air=air_segment(origin,ray,field,limit);
    if air.x>=air.y {air=vec2(limit,0.0);}
    // First hit, final exit, and the empty interval between the two
    // ranges if disjoint. A single interval has no gap before its end.
    if deep.y==0.0 {return vec4(air,air.y,air.y);}
    if air.y==0.0 {return vec4(deep,deep.y,deep.y);}
    return vec4(min(deep.x,air.x),max(deep.y,air.y),min(deep.y,air.y),max(deep.x,air.x));
}

// Advection is separate from deformation by wind shear. Projecting
// onto the weighted shear axis stretches the fine filaments.
const ICE_VERTICAL=0.33;
fn ice_axes(point: vec3<f32>, wind:vec2<f32>) -> vec3<f32> {
    let fibres=point.xz-wind*dot(point.xz,wind);
    return vec3(fibres.x,point.y*ICE_VERTICAL,fibres.y);
}

// Lengths in metres. The view revisits the first probes made by
// the lighting pass. The compressed beam stores exp(-BEAM_RATE*tau).
const BEAM_RATE=0.15;
const SUN_OFFSET=55.0;
const SUN_STEP=190.0;
const SKY_STEP=235.0;
const GROUND_STEP=168.0;
const DIFFUSE_LONG=0.21;
const DIFFUSE_SHORT=0.67;
const SKY_LONG_WEIGHT=0.74;

// Saturation curve shared by the coarse lighting and the fine ray.
// Thin margins mix out before the warmer, denser interior.
fn liquid_extinction(amount: f32) -> f32 {
    return smoothstep(LIQUID_EDGE,LIQUID_CORE,amount);
}

// Represent ice in units of the dense liquid optical coefficient.
// Retain a continuous thin tail as the anvil spreads and dries out.
fn ice_extinction(ice:f32)->f32{
    return (ICE_SIGMA/WATER_SIGMA)*ice*(ICE_TAIL+(1.0-ICE_TAIL)*ice);
}

fn ice_coordinates(point: vec3<f32>, field: FrontParams) -> vec3<f32> {
    let shift=field.outflow.zw;
    return ice_axes(point-vec3(shift.x,0.0,shift.y),field.outflow.xy);
}

// Resolve the same fraction of a shallow cloud's overturning depth
// in the optical probes, main ray and reflected sky.
fn path_scale(field:FrontParams)->f32{
    return field.occupied[0].w;
}

// Advection in the local frame. Shear varies across the column. Vertical
// displacement must be a translation, otherwise the texture flattens out
// when integrated ascent reaches the height of the cloud.
fn advect_billows(point: vec3<f32>, field: FrontParams) -> vec3<f32> {
    if field.deck.w>0.0 {return point-vec3(field.deck.x,0.0,field.deck.y);}
    let fraction=smoothstep(0.0,field.span.y,point.y);
    return point-field.detail.xyz*vec3(fraction,1.0,fraction);
}
