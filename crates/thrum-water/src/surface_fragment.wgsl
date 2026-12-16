struct Output { @location(0) colour:vec4<f32>,@location(1) motion:vec2<f32>,@location(2) reactive:f32, }
// Single scattering between the two solved interfaces. Integrate the
// exponential along the complete refracted sightline. Each sample has
// a remaining distance to the solar entry plane as well as a distance
// back to the observer. Their optical depths are linear along that line.
fn jet_scatter(ray:vec3<f32>, sun:vec3<f32>, exterior:vec3<f32>,
        thickness:f32, distance:f32, transmission:vec3<f32>)->vec3<f32> {
    let c=dot(sun,exterior);
    if c<=0.0 {return vec3(0.);}
    let n=1.333;
    let beam=refract(-sun,exterior,1.0/n);
    let entry=-dot(beam,exterior);
    let path=thickness/entry;
    let k=sheet_extinction();
    let incoming=sheet_transmission(path);
    let dt=k*abs(path-distance);
    // The limit at equal path lengths is the common transmission.
    let mean=select(abs(incoming-transmission)/max(dt,vec3(0.001)),
        (incoming+transmission)*0.5,dt<vec3(0.003));
    // Pure seawater at 650, 550 and 460 nm. Bound a spectrally
    // neutral particle contribution by the remaining extinction.
    let molecular=min(vec3(0.0007,0.0015,0.0031),k);
    let available=k-molecular-vec3(0.340,0.0565,0.00979);
    let particles=max(0.0,min(min(available.r,available.g),available.b));
    let g=0.9185;
    let mu=clamp(dot(beam,-ray),-1.0,1.0);
    let r=inverseSqrt(1.0+g*g-2.0*g*mu);
    let scatter=(0.75*(1.0+mu*mu)*molecular+particles*(1.0-g*g)*r*r*r)/(4.0*3.14159265);
    // Flux through the exterior, then water-to-air radiance conversion.
    let flux=(c/entry)*(1.0-water_fresnel(c))/(n*n);
    return scatter*(flux*distance)*mean;
}

struct FilteredLayer { slope:vec2<f32>, second:vec3<f32>, differential:vec3<f32>, }
fn filtered_layer(t:texture_2d_array<f32>,s:sampler,uv:vec2<f32>,dx:vec2<f32>,dy:vec2<f32>,layer:i32)->FilteredLayer {
    let derivative=sample_field(t,s,uv,layer+1,dx,dy);
    let moments=sample_field(t,s,uv,layer+3,dx,dy);
    return FilteredLayer(derivative.xy,moments.xyz,vec3(derivative.zw,moments.w));
}
// A magnified cubic reconstruction has an intrinsic width of one
// third of a texel squared per axis. In the limit of a point sample
// return that part of the slope covariance to the coherent ripple.
// Interpolate raw moments so that fading the coherent part never
// deletes it. A two-texel-wide box already covers the cubic variance.
fn resolved_wind(m:FilteredLayer, band:u32, dx:vec2<f32>, dy:vec2<f32>, scale:f32)->FilteredLayer {
    if water.overlay.w<3u {return m;}
    let cell=256./scale;
    let trace=(dot(dx,dx)+dot(dy,dy))*cell*cell;
    let share=max(0.,1.0-0.25*trace);
    let g=water.recovery[band];
    let full=mat2x2(g.xy,g.yz)*m.slope;
    let second=vec3(full.x*full.x,full.x*full.y,full.y*full.y);
    return FilteredLayer(mix(m.slope,full,share),mix(m.second,second,share),m.differential);
}

// Rotate the upward tangent frame onto the *oriented* material sheet.
// Taking a horizontal slope instead would flip the reflection across a
// vertical wall and would give the underside of an arch an upper sky.
fn wave_frame(normal: vec3<f32>, tangent_x: vec3<f32>, tangent_z: vec3<f32>) -> mat3x3<f32> {
    // At the roof the normal can point straight down. A frame inferred
    // from just that normal would spin there. Keep the two directions of
    // the displaced material grid and remove scale and shear.
    let x = tangent_x - normal * dot(normal, tangent_x);
    let z = tangent_z - normal * dot(normal, tangent_z);
    var u = x + cross(normal, z);
    if dot(u, u) <= 1e-12 {
        let axis = select(vec3(0.0, 0.0, 1.0), vec3(1.0, 0.0, 0.0), abs(normal.z) > 0.8);
        u = cross(normal, axis);
    }
    u = normalize(u);
    return mat3x3(u, normal, cross(u, normal));
}

// Pull a world ray into the plane of the solved section along the
// *moving* crest, following its oblique phase. A straight extrusion would
// incorrectly shade everything directly along the crest at low Sun.
fn sky_window(axis:vec2<f32>, x:vec3<f32>, z:vec3<f32>, angles:vec2<f32>) -> mat2x3<f32> {
    let along=vec2(-axis.y,axis.x);
    let tangent=normalize(x*axis.x+z*axis.y);
    let normal=normalize(cross(x*along.x+z*along.y,tangent));
    let run=x*along.x+z*along.y;
    let across=tangent-vec3(along.x,0.0,along.y)*dot(run,tangent)/max(dot(run.xz,along),0.01);
    let s=sin(angles);
    let c=cos(angles);
    let gain=length(vec2(dot(normal.xz,axis),normal.y));
    let up=normal/max(gain,0.01);
    return mat2x3(normalize(up*c.x+across*s.x),normalize(up*c.y-across*s.y));
}

fn sky_fraction(window: mat2x3<f32>, ray:vec3<f32>, radius:f32) -> f32 {
    let edge=min(dot(window[0],ray),dot(window[1],ray));
    return smoothstep(-radius,radius,edge);
}

// Midpoints of 24 equal log-wavenumber intervals from the highest
// cascade's Nyquist edge down to 1 cm. The angular permutation 7i mod 24
// spreads neighbouring intervals. Its second moment is exactly isotropic.
// Phase speed includes surface tension at the surface of water at 20 C.
struct FineWaves {
    slope: vec2<f32>,
    resolved: vec3<f32>,
}
fn fine_slopes(position: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, tail: f32) -> FineWaves {
    var fine: FineWaves;
    let k0 = 3.14159265 * 256.0 / water.lengths.z;
    let k1 = 628.3185307;
    // The projected width is a conservative rejection when a subpixel
    // footprint cannot resolve even the longest period in the tail.
    let area = abs(dx.x*dy.y-dx.y*dy.x);
    if tail <= 0.0 || k0>=k1 || k0*area > 4.443*sqrt(dot(dx,dx)+dot(dy,dy)) {
        return fine;
    }
    let modes = array<vec4<f32>,24>(
        vec4(0.9927573,0.1201368,2.206026,0.0208333),
        vec4(-0.3729878,0.9278363,4.228018,0.0625000),
        vec4(-0.7996847,-0.6004202,0.844460,0.1041667),
        vec4(0.7869350,-0.6170359,4.621723,0.1458333),
        vec4(0.3923371,0.9198215,2.993435,0.1875000),
        vec4(-0.9900237,0.1409012,2.242783,0.2291667),
        vec4(0.1201368,-0.9927573,2.369766,0.2708333),
        vec4(0.9278363,0.3729878,3.374385,0.3125000),
        vec4(-0.6004202,0.7996847,5.256638,0.3541667),
        vec4(-0.6170359,-0.7869350,1.733342,0.3958333),
        vec4(0.9198215,-0.3923371,5.370867,0.4375000),
        vec4(0.1409012,0.9900237,3.602841,0.4791667),
        vec4(-0.9927573,-0.1201368,2.712451,0.5208333),
        vec4(0.3729878,-0.9278363,2.699696,0.5625000),
        vec4(0.7996847,0.6004202,3.564577,0.6041667),
        vec4(-0.7869350,0.6170359,5.307092,0.6458333),
        vec4(-0.3923371,-0.9198215,1.644058,0.6875000),
        vec4(0.9900237,-0.1409012,5.141845,0.7291667),
        vec4(-0.1201368,0.9927573,3.234081,0.7708333),
        vec4(-0.9278363,-0.3729878,2.203953,0.8125000),
        vec4(0.6004202,-0.7996847,2.051460,0.8541667),
        vec4(0.6170359,0.7869350,2.776602,0.8958333),
        vec4(-0.9198215,0.3923371,4.379380,0.9375000),
        vec4(-0.1409012,-0.9900237,0.576608,0.9791667)
    );
    let variance = tail / 12.0;
    let amplitude = sqrt(2.0*variance);
    let advance = exp2(log2(k1/k0)/24.0);
    var k=k0*sqrt(advance);
    for (var i=0u;i<24u;i++) {
        let q = modes[i];
        let dir = q.xy;
        let omega=sqrt(k*(9.80665 + 0.0000728*k*k));
        let phase=k*dot(position,dir)+q.z-omega*view.camera_xyz_time.w;
        let width=k*vec2(dot(dx,dir),dot(dy,dir));
        let cutoff=1.0-smoothstep(1.5708,3.14159,max(abs(width.x),abs(width.y)));
        let exposure=0.5*omega*water.level_dt_reset.y;
        let f=cutoff*exp(-(dot(width,width)+exposure*exposure)/24.0);
        fine.slope+=(amplitude*f*sin(phase))*dir;
        fine.resolved+=variance*f*f*vec3(dir.x*dir.x,dir.x*dir.y,dir.y*dir.y);
        k*=advance;
    }
    return fine;
}

// A short path across a breaker. Downward rays can see another
// reflection from the trough. Upward rays can pass through the lip.
struct SkyPassage {
    window:mat2x3<f32>,
    width:f32,
    water_light:vec3<f32>,
    attenuation:vec3<f32>,
}
fn facet_environment(ray:vec3<f32>, passage:SkyPassage)->vec3<f32> {
    let across=PLUNGING_SURF && passage.width>0.0;
    let elevation=select(ray.y,abs(ray.y),across);
    let direction=normalize(vec3(ray.x,max(0.001,elevation),ray.z));
    var sky=environment_sky_radiance(direction);
    if across {
        // Integrate the visible part of each facet, not the mean
        // direction. Approximate the opposing patch by a horizontal
        // interface and the roof by a locally parallel water sheet.
        let opening=sky_fraction(passage.window,ray,passage.width);
        let r=water_fresnel(abs(ray.y));
        let bent=sqrt(1.0-(1.0-ray.y*ray.y)/(1.333*1.333));
        let through=pow(passage.attenuation,vec3(1.0/bent))*((1.0-r)*(1.0-r));
        let weight=mix(vec3(r),through,smoothstep(-passage.width,passage.width,ray.y));
        let opposite=mix(passage.water_light,sky,weight);
        sky=mix(opposite,sky,opening);
    }
    return sky;
}

fn sample_facet_rule(order:u32, slope: vec2<f32>, covariance: vec3<f32>, v: vec3<f32>, frame: mat3x3<f32>, passage: SkyPassage) -> vec4<f32> {
    // Integrate visible unresolved facets, clamping each reflected direction
    // before the lent sky lookup. A prefiltered cube at the horizon would
    // already include its ground hemisphere even if its centre were clamped.
    // Tensor Gauss-Hermite rules for a standard normal. All three
    // preserve mean and variance along both axes of the slope ellipse.
    var nodes=vec4(-2.334414218,-0.741963784,0.741963784,2.334414218);
    var weights=vec4(0.045875855,0.454124145,0.454124145,0.045875855);
    if order == 2u {
        nodes=vec4(-1.0,1.0,0.0,0.0);
        weights=vec4(0.5,0.5,0.0,0.0);
    } else if order == 3u {
        nodes=vec4(-1.732050808,0.0,1.732050808,0.0);
        weights=vec4(1.0,4.0,1.0,0.0)/6.0;
    }
    let a=sqrt(max(0.0,covariance.x));
    let limit=sqrt(max(0.0,covariance.x*covariance.z));
    let b=clamp(covariance.y,-limit,limit)/max(a,0.000001);
    let c=sqrt(max(0.0,covariance.z-b*b));
    var result=vec4(0.0);var visible=0.0;
    for(var i=0u;i<order;i++){for(var j=0u;j<order;j++) {
        let s=slope+vec2(a*nodes[i],b*nodes[i]+c*nodes[j]);
        let weight=weights[i]*weights[j]*max(0.0,v.y-dot(v.xz,s));
        if weight==0.0 { continue; }
        let n=normalize(vec3(-s.x,1.0,-s.y));
        let ray=frame*reflect(-v,n);
        let f=water_fresnel(dot(n,v));
        let sky=facet_environment(ray,passage);
        result+=weight*vec4(sky*f,f);visible+=weight;
    }}
    // Every quadrature node can fall behind the eye's horizon, even
    // on a visible triangle. As the last projected area vanishes, its
    // Fresnel factor tends to one and its reflection tends to -v.
    // Continue that limit through the same sky window and opposing lip.
    if visible<=0.0 {return vec4(facet_environment(-(frame*v),passage),1.0);}
    return result/visible;
}

// Each view has one order. Give the compiler constant loop bounds
// without asking for a second pipeline when the setting changes.
fn reflected_sky(slope:vec2<f32>, covariance:vec3<f32>, v:vec3<f32>,
                 frame:mat3x3<f32>, passage:SkyPassage)->vec4<f32>{
    if water.overlay.w==4u {return sample_facet_rule(4u,slope,covariance,v,frame,passage);}
    if water.overlay.w==3u {return sample_facet_rule(3u,slope,covariance,v,frame,passage);}
    return sample_facet_rule(2u,slope,covariance,v,frame,passage);
}
