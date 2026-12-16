struct Output { @location(0) colour:vec4<f32>,@location(1) motion:vec2<f32>,@location(2) reactive:f32, }
struct FilteredLayer { slope:vec2<f32>, second:vec3<f32>, differential:vec3<f32>, }
fn filtered_layer(t:texture_2d_array<f32>,s:sampler,uv:vec2<f32>,dx:vec2<f32>,dy:vec2<f32>,layer:i32)->FilteredLayer {
    let derivative=sample_field(t,s,uv,layer+1,dx,dy);
    let moments=sample_field(t,s,uv,layer+3,dx,dy);
    return FilteredLayer(derivative.xy,moments.xyz,vec3(derivative.zw,moments.w));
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

fn reflected_sky(slope: vec2<f32>, covariance: vec3<f32>, v: vec3<f32>, frame: mat3x3<f32>) -> vec4<f32> {
    // Integrate visible unresolved facets, clamping each reflected direction
    // before the lent sky lookup. A prefiltered cube at the horizon would
    // already include its ground hemisphere even if its centre were clamped.
    // Tensor Gauss-Hermite rules for a standard normal. All three
    // preserve mean and variance along both axes of the slope ellipse.
    let order = clamp(water.overlay.w, 2u, 4u);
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
        let n=normalize(vec3(-s.x,1.0,-s.y));
        let ray=frame*reflect(-v,n);
        let f=water_fresnel(dot(n,v));
        let weight=weights[i]*weights[j]*max(0.0,v.y-dot(v.xz,s));
        var sky=environment_sky_radiance(normalize(vec3(ray.x,max(0.001,ray.y),ray.z)));
        if PLUNGING_SURF {
            // Rays turned down into the trough see reflected light from
            // water rather than a full-strength strip of bright horizon.
            let below = (1.0 - smoothstep(-0.19, 0.12, ray.y)) * (1.0 - smoothstep(0.38, 0.98, frame[1].y));
            sky *= mix(vec3(1.0), min(vec3(1.0), water.scatter.rgb * 5.2 + 0.13), below);
        }
        result+=weight*vec4(sky*f,f);visible+=weight;
    }}
    return result/max(visible,0.0000001);
}
