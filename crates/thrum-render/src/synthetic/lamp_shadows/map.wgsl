struct LampMaps {
    lamps: array<vec4<f32>,256>,
}
// `count.x` maps to fill. A device that draws them has the side of a face of the cube round a lamp
// and the faces in a row of the image beside it. Each map has its lamp's place and reach, the axes of
// the lamp's body with the map's number, the near plane of its faces (zero for a map without any) and
// the height of whoever carries the lamp beside them, and that person's foot and radius.
struct LampMapRefresh {
    count: vec4<u32>,
    maps: array<array<vec4<f32>,5>,32>,
}

// For each map the things of the ray scene that its lamp shines through: whoever carries it, and what they
// wear and hold. The rest of a row is the last `u32`.
struct LampCarriers {
    things: array<array<vec4<u32>,16>,32>,
}

// The maps of a device that draws them, in one buffer with the lamps they belong to: a portable
// device has no uniform or image left for them.
struct DrawnLampMaps {
    lamps: array<vec4<f32>,256>,
    distances: array<array<f32,262144>,32>,
}

// The octahedral map round a lamp: every direction from it on one square, with a gutter that
// repeats the texels across each edge so a filter never sees a seam.
const LAMP_MAP_SIDE: f32 = 508.0;
const LAMP_MAP_GUTTER: f32 = 2.0;
const LAMP_MAP_TEXELS: u32 = 512u;
// How far apart two texels' directions are on average, in radians: sqrt(4 pi)/508.
const LAMP_MAP_STEP: f32 = 0.007;

// Coordinates past an edge fold back on to the square, as the directions beyond it do.
fn lamp_map_direction(uv: vec2<f32>) -> vec3<f32> {
    var p = uv*2.0-1.0;
    if abs(p.x) > 1.0 { p = vec2(sign(p.x)*2.0-p.x,-p.y); }
    if abs(p.y) > 1.0 { p = vec2(-p.x,sign(p.y)*2.0-p.y); }
    let z = 1.0-abs(p.x)-abs(p.y);
    let fold = max(-z,0.0);
    return normalize(vec3(p-select(vec2(-fold),vec2(fold),p >= vec2(0.0)),z));
}

// `lamp_map_direction` of four points at once, and how far each runs along `normal`.
fn lamp_map_slopes(u: vec4<f32>, v: vec4<f32>, normal: vec3<f32>) -> vec4<f32> {
    var x = u*2.0-1.0;
    var y = v*2.0-1.0;
    let past_x = abs(x) > vec4(1.0);
    y = select(y,-y,past_x);
    x = select(x,sign(x)*2.0-x,past_x);
    let past_y = abs(y) > vec4(1.0);
    x = select(x,-x,past_y);
    y = select(y,sign(y)*2.0-y,past_y);
    let z = 1.0-abs(x)-abs(y);
    let fold = max(-z,vec4(0.0));
    x -= select(-fold,fold,x >= vec4(0.0));
    y -= select(-fold,fold,y >= vec4(0.0));
    return (x*normal.x+y*normal.y+z*normal.z)*inverseSqrt(x*x+y*y+z*z);
}

fn lamp_map_point(direction: vec3<f32>) -> vec2<f32> {
    let p = direction.xy/(abs(direction.x)+abs(direction.y)+abs(direction.z));
    let folded = (1.0-abs(p.yx))*select(vec2(-1.0),vec2(1.0),p >= vec2(0.0));
    return select(folded,p,direction.z >= 0.0)*0.5+0.5;
}
