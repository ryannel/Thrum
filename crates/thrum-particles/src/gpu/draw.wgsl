@group(1) @binding(0) var depth_image: texture_depth_2d;
@group(2) @binding(0) var<storage, read> placed: array<Lit>;

struct Corner {
    @builtin(position) clip: vec4f,
    @location(0) local: vec2f,
    @location(1) @interpolate(flat) edge: vec2f,
    @location(2) @interpolate(flat) light: vec4f,
}

@vertex
fn quad(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> Corner {
    let drop = placed[index];
    if drop.light.a <= 0.0 {
        return Corner(vec4f(0.0,0.0,-1.0,1.0), vec2f(0.0),vec2f(0.0),vec4f(0.0));
    }
    let corner = vec2f(f32(vertex & 1u), f32(vertex >> 1u)) * 2.0 - 1.0;
    let offset = corner.x * drop.axes.xy + corner.y * drop.axes.zw;
    let clip = vec4f(drop.centre.xy + offset,drop.centre.z,1.0);
    let e = unpack2x16unorm(drop.edge);
    return Corner(clip,corner,vec2f(e.x / max(1.0 - e.x,1e-5),e.y),drop.light);
}

struct Coverage {
    @location(0) colour: vec4f,
    @location(2) reactive: f32,
}

@fragment
fn scatter_fragment(input: Corner) -> Coverage {
    let radial = length(input.local);
    let softness = clamp(max(input.edge.y,0.5*fwidth(radial)),0.001,1.0);
    if radial >= 1.0 { discard; }
    let z = textureLoad(depth_image,vec2i(input.clip.xy),0);
    if z >= input.clip.z { discard; }
    let xy = input.clip.xy * view_aux.viewport_inv_viewport.zw * vec2f(2.0,-2.0)+vec2f(-1.0,1.0);
    let inv = view_aux.inverse_view_proj;
    let back = inv * vec4f(xy,z,1.0);
    let here = inv * vec4f(xy,input.clip.z,1.0);
    let gap = length(back.xyz / max(back.w,1e-8) - here.xyz / max(here.w,1e-8));
    let contact = smoothstep(0.0,max(0.005,input.edge.x),gap);
    let alpha = input.light.a * contact * (1.0-smoothstep(1.0-softness,1.0,radial));
    return Coverage(vec4f(input.light.rgb * alpha,alpha),alpha);
}
