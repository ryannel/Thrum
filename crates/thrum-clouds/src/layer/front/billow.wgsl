// Two scales of advected billows. The view and its neighbouring
// optical paths use the same distribution.
fn liquid_variation(large:f32, small:vec4<f32>)->f32{
    return 0.63*large+0.27*small.r+0.10*small.g;
}

struct Billow {
    warped:vec3<f32>,
    large:f32,
    variation:f32,
}

fn liquid_billow(flow:vec3<f32>,lod:vec2<f32>)->Billow{
    let large=textureSampleLevel(billows,periodic_filter,flow/7600.0,lod.x);
    let uvw=flow+vec3(470.0,290.0,470.0)*(large.agb-0.5);
    let small=textureSampleLevel(billows,periodic_filter,uvw/3120.0,lod.y);
    return Billow(uvw,large.r,liquid_variation(large.r,small));
}

// A deep cloud applies offset and response to density variation.
// A shallow thermal uses them to turn the percentile into liquid
// fraction. Resolve this once per view sample for all the light paths.
struct LiquidEdge {
    offset:f32,
    response:f32,
    mean:f32,
    weight:f32,
}

fn thermal_edge(mean:f32,level:f32)->LiquidEdge{
    // For a uniform rank U the mean of saturate((U-b)/w) is a
    // triangle at either tail and linear in between. Invert that
    // integral. The transition spans 30% of the distribution.
    let width=0.30;
    let tail=min(mean,1.0-mean);
    let span=select(tail+0.5*width,sqrt(2.0*width*tail),tail<0.5*width);
    let threshold=select(1.0-span,span-width,mean>0.5);
    let weight=1.0-smoothstep(0.0,2.0,level);
    return LiquidEdge(threshold,1.0/width,mean,weight);
}

fn thermal_density(variation:f32, edge:LiquidEdge)->f32{
    // Cumulative distribution of the advected Worley mixture.
    let t=saturate((variation-0.126)/0.68);
    let rank=saturate(t*t*t*(10.0+t*(6.0*t-15.0)));
    return mix(edge.mean,saturate((rank-edge.offset)*edge.response),edge.weight);
}
