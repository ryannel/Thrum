struct LampMaps {
    lamps: array<vec4<f32>,256>,
}
// `count.x` maps to fill. A device that draws them has the side of a face of the cube round a lamp
// and the faces in a row of the image beside it, and the near plane in each map's third lane.
struct LampMapRefresh {
    count: vec4<u32>,
    maps: array<array<vec4<f32>,4>,32>,
}

// The maps of a device that draws them, in one buffer with the lamps they belong to: a portable
// device has no uniform or image left for them.
struct DrawnLampMaps {
    lamps: array<vec4<f32>,256>,
    distances: array<f32>,
}

// The octahedral map round a lamp: every direction from it on one square, with a gutter that
// repeats the texels across each edge so a filter never sees a seam.
const LAMP_MAP_SIDE: f32 = 252.0;
const LAMP_MAP_GUTTER: f32 = 2.0;
const LAMP_MAP_TEXELS: u32 = 256u;

// Coordinates past an edge fold back on to the square, as the directions beyond it do.
fn lamp_map_direction(uv: vec2<f32>) -> vec3<f32> {
    var p = uv*2.0-1.0;
    if abs(p.x) > 1.0 { p = vec2(sign(p.x)*2.0-p.x,-p.y); }
    if abs(p.y) > 1.0 { p = vec2(-p.x,sign(p.y)*2.0-p.y); }
    let z = 1.0-abs(p.x)-abs(p.y);
    let fold = max(-z,0.0);
    return normalize(vec3(p-select(vec2(-fold),vec2(fold),p >= vec2(0.0)),z));
}

fn lamp_map_point(direction: vec3<f32>) -> vec2<f32> {
    let p = direction.xy/(abs(direction.x)+abs(direction.y)+abs(direction.z));
    let folded = (1.0-abs(p.yx))*select(vec2(-1.0),vec2(1.0),p >= vec2(0.0));
    return select(folded,p,direction.z >= 0.0)*0.5+0.5;
}
