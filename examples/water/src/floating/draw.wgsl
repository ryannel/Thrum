struct FloatingVertex {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec3<f32>,
    @location(3) model0: vec4<f32>,
    @location(4) model1: vec4<f32>,
    @location(5) model2: vec4<f32>,
    @location(6) model3: vec4<f32>,
    @location(7) previous0: vec4<f32>,
    @location(8) previous1: vec4<f32>,
    @location(9) previous2: vec4<f32>,
    @location(10) previous3: vec4<f32>,
    @location(11) valid: u32,
    @location(12) hold_level: f32,
}

struct FloatingFragment {
    @builtin(position) position: vec4<f32>,
    @location(0) current_clip: vec4<f32>,
    @location(1) world: vec3<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) clip_delta: vec4<f32>,
    @location(4) @interpolate(flat) valid: u32,
    @location(5) colour: vec3<f32>,
    @location(6) object_position: vec3<f32>,
    @location(7) wet_line: f32,
    @location(8) @interpolate(flat) body: u32,
}

@vertex fn floating_vertex(input: FloatingVertex, @builtin(instance_index) index:u32) -> FloatingFragment {
    let model = mat4x4(input.model0, input.model1, input.model2, input.model3);
    let previous = mat4x4(input.previous0, input.previous1, input.previous2, input.previous3);
    let local = vec4(input.position, 1.0);
    let world = model * local;
    var out: FloatingFragment;
    out.position = view.view_proj * world;
    out.current_clip = view.unjittered_view_proj * world;
    out.world = world.xyz;
    out.object_position = local.xyz;
    out.wet_line = input.hold_level;
    out.body = index;
    out.normal = normalize((model * vec4(input.normal, 0.0)).xyz);
    out.clip_delta = view.previous_view_proj * (previous * local) - out.current_clip;
    out.valid = input.valid;
    out.colour = input.colour;
    return out;
}

fn receiver_vertex(input: FloatingFragment) -> VertexOutput {
    var motion: VertexOutput;
    motion.position = input.position;
    motion.world_position = input.world;
    motion.current_clip = input.current_clip;
    motion.clip_delta = input.clip_delta;
    motion.history_valid = input.valid;
    return motion;
}

@fragment fn floating_fragment(input: FloatingFragment) -> OpaqueFragmentOutput {
    let colour = floating_colour(input);
    return OpaqueFragmentOutput(vec4(colour, 1.0), motion_vector(receiver_vertex(input)), select(1.0, 0.0, input.valid != 0u), 0xffffffffu);
}

// The active sun path owns immersion, focusing and the exit height. In air
// the clear coat of a damp surface still sees the sky directly.
struct ReceiverSun {
    factor: f32,
    depth: f32,
}

fn receiver_sun(point: vec3<f32>, normal: vec3<f32>, clip: vec4<f32>) -> ReceiverSun {
    return receiver_at(point,normal,clip,-1.);
}

fn receiver_direct(base: vec3<f32>, metal: f32, roughness: f32, n: vec3<f32>,
                   l: vec3<f32>, v: vec3<f32>, irradiance: vec3<f32>, p: vec3<f32>,
                   depth: f32) -> vec3<f32> {
    if depth<=0.0 {
        let h=normalize(v+l);
        let grazing=pow(max(1.0-dot(v,h),0.0),5.0);
        return direct_brdf(base,metal,roughness,n,l,v,irradiance,h,grazing);
    }
    // Use the same mean interface as the path to the sun. An immersed eye
    // sees the receiver directly. A view through the surface sees it inside
    // Snell's window. This also keeps air-side grazing highlights off the bed.
    let up=vec3(0.0,1.0,0.0);
    let incoming=-refract(-l,up,1.0/1.333);
    var outgoing=v;
    if view.camera_xyz_time.y>p.y+depth {
        outgoing=-refract(-v,up,1.0/1.333);
    }
    if dot(incoming,n)<=0.0 || dot(outgoing,n)<=0.0 { return vec3(0.0); }
    let h=normalize(incoming+outgoing);
    let grazing=pow(max(1.0-dot(outgoing,h),0.0),5.0);
    // F0 for water against a dielectric of index 1.5. Pass an explicit
    // F0 to the shared GGX specular lobe, then add the diffuse remainder.
    let ratio=(1.5-1.333)/(1.5+1.333);
    let f0=mix(vec3(ratio*ratio),base,metal);
    let specular=direct_brdf(f0,1.0,roughness,n,incoming,outgoing,irradiance,h,grazing);
    let transmitted=(1.0-metal)*(1.0-grazing)*(vec3(1.0)-f0);
    return specular+transmitted*base*irradiance*(max(0.0,dot(n,incoming))/3.14159265);
}
