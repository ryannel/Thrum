@group(0) @binding(0) var<uniform> storm: FrontParams;
@group(0) @binding(1) var bank: texture_3d<f32>;
@group(0) @binding(2) var linear_clamp: sampler;
@group(0) @binding(3) var light_field: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(4) var shadow_field: texture_storage_2d<rgba16float, write>;

fn coarse_sigma(sample: vec3<f32>) -> f32 {
    let amount = max(sample.r, sample.g*0.68);
    return 0.009 * smoothstep(0.072,0.73,amount) + sample.b * 0.00049;
}

fn towards_light(uv: vec3<f32>, ray: vec3<f32>) -> f32 {
    let delta = ray/storm.span.xyz;
    var depth = 0.0;
    var step = 190.0;
    var distance = 55.0;
    for (var i=0u;i<13u && depth<22.0;i++) {
        let p=uv + delta*(distance+0.5*step);
        depth += coarse_sigma(textureSampleLevel(bank,linear_clamp,p,0.0).rgb)*step;
        distance += step;
        step *= 1.29;
    }
    return depth;
}

@compute @workgroup_size(8,4,4)
fn illuminate(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=textureDimensions(light_field);
    let uv=(vec3<f32>(id)+0.5)/vec3<f32>(size);
    let c=textureLoad(bank,id,0).rgb;
    let water=max(c.x,0.68*c.y);
    var beam=1.0;
    var zenith=1.0;
    let mass=water+c.z;
    if mass>0.0 {
        beam=exp(-0.15*towards_light(uv,storm.sun.xyz));
        zenith=exp(-0.105*towards_light(uv,vec3(0.0,1.0,0.0)));
    }
    // Filter the light weighted by the local mass. Clear neighbours must
    // not leak sunlight into a deeply shadowed base or a rain shaft.
    textureStore(light_field,id,vec4(water,beam*mass,zenith*mass,c.z));
}

@compute @workgroup_size(8,8)
fn shadow(@builtin(global_invocation_id) id:vec3<u32>) {
    let size=textureDimensions(shadow_field);
    if any(id.xy>=size) {return;}
    let xz=storm.receiver.xy+(vec2<f32>(id.xy)+0.5)*(storm.receiver.z/vec2<f32>(size));
    let origin=frontal_position(vec3(xz.x,storm.receiver.w,xz.y),storm);
    let bounds=front_interval(origin,storm.sun.xyz,storm);
    var tau=0.0;
    if bounds.y>bounds.x && storm.sun.w>0.0 {
        let step=(bounds.y-bounds.x)/32.0;
        for(var i=0u;i<32u && tau<12.0;i++) {
            let at=bounds.x+(f32(i)+0.5)*step;
            let uv=frontal_uv(origin+at*storm.sun.xyz,storm);
            tau+=coarse_sigma(textureSampleLevel(bank,linear_clamp,uv,0.0).rgb)*step;
        }
    }
    textureStore(shadow_field,id.xy,vec4(tau*storm.sun.w,0.0,0.0,0.0));
}
