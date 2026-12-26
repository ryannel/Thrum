// Four texels of a lamp's map beside the point. Each block is a value of its own and not a row of an array,
// which costs a room of four lamps a quarter of a millisecond more.
struct LampBlock {
    // How far off what each of four texels sees is, and whether it stands clear of the point.
    far: vec4<f32>,
    clear: vec4<f32>,
}
fn lamp_block(corner: vec2<f32>, layer: u32, texel: vec2<f32>, nearness: f32, height: f32, lit_normal: vec3<f32>) -> LampBlock {
    let far = lamp_map_block(corner,layer);
    // A gather answers in the order (0,1), (1,1), (1,0), (0,0).
    let x = corner.x+vec4(0.5,1.5,1.5,0.5)-LAMP_MAP_GUTTER;
    let y = corner.y+vec4(1.5,1.5,0.5,0.5)-LAMP_MAP_GUTTER;
    // Toward the horizon of a surface its plane runs off to nothing, and anything behind the
    // point would shade it. What shades it is nearer than the point itself.
    let plane = max(vec4(nearness),lamp_map_slopes(x/LAMP_MAP_SIDE,y/LAMP_MAP_SIDE,lit_normal)/height);
    // A wall that meets the surface beside the point stands nearer the lamp the further its
    // texel lies to the side, without standing in the way. It does so the faster the more light
    // grazes it, as it does a door set back in its frame: three lets one through that light
    // meets at a third of a right angle.
    let aside_x = x+LAMP_MAP_GUTTER-texel.x;
    let aside_y = y+LAMP_MAP_GUTTER-texel.y;
    let aside = LAMP_MAP_STEP*sqrt(aside_x*aside_x+aside_y*aside_y);
    let clear = step(0.995-3.0*aside,far*plane);
    return LampBlock(far,clear);
}

// How much of a lamp's light reaches this point past what stands round the lamp, filtered over
// three texels.
//
// Each texel is compared with the plane of the surface in that texel's own direction, so a surface seen at a
// slant does not shade itself. A texel that sees something nearer than what shades the point is no sign of
// light: it looks at the front of the same thing, or at the foot of a wall that the point stands behind.
//
// The edge runs a third of the way into the lit side only: past the middle of the filter a texel sees round the
// foot of a wall into the next room. Were it to run further, whatever lay beside a frame, a book or a strip of
// paper would be black for a texel or two, and the whole room would look drawn round in ink.
fn lamp_seen(index: u32, point: vec3<f32>, normal: vec3<f32>, arrives: vec3<f32>) -> f32 {
    if index >= 256u || all(arrives <= vec3(0.0)) { return 1.0; }
    let map = lamp_map_of(index);
    if map.w < 0.0 { return 1.0; }
    let away = point-map.xyz;
    // Winding flips under mirrored transforms and light falls on a leaf's either side. The side
    // that faces the lamp is the lit one.
    let lit_normal = select(normal,-normal,dot(normal,away) > 0.0);
    let lifted = away+lit_normal*(0.01+0.004*length(away));
    let distance = length(lifted);
    let height = dot(lifted,lit_normal);
    if distance <= 1e-4 || height >= -1e-5 { return 1.0; }
    let uv = lamp_map_point(lifted/distance);
    let nearness = 1.0/distance;
    let texel = LAMP_MAP_GUTTER+uv*LAMP_MAP_SIDE;
    let first = floor(texel-0.5)-1.0;
    let part = texel-0.5-floor(texel-0.5);
    let layer = u32(map.w);
    let a = lamp_block(first,layer,texel,nearness,height,lit_normal);
    let b = lamp_block(first+vec2(2.0,0.0),layer,texel,nearness,height,lit_normal);
    let c = lamp_block(first+vec2(0.0,2.0),layer,texel,nearness,height,lit_normal);
    let d = lamp_block(first+vec2(2.0,2.0),layer,texel,nearness,height,lit_normal);
    // How far off the furthest thing is that shades the point.
    let shades = max(max(a.far*(1.0-a.clear),b.far*(1.0-b.clear)),max(c.far*(1.0-c.clear),d.far*(1.0-d.clear)));
    let shade = max(max(shades.x,shades.y),max(shades.z,shades.w));
    if shade == 0.0 { return 1.0; }
    // A gather answers in the order (0,1), (1,1), (1,0), (0,0), and the outer texels count for the part of them
    // that lies under the filter.
    let low = 1.0-part;
    let seen = dot(a.clear*step(vec4(shade),a.far),vec4(low.x,1.0,1.0,low.x)*vec4(1.0,1.0,low.y,low.y))
        +dot(b.clear*step(vec4(shade),b.far),vec4(1.0,part.x,part.x,1.0)*vec4(1.0,1.0,low.y,low.y))
        +dot(c.clear*step(vec4(shade),c.far),vec4(low.x,1.0,1.0,low.x)*vec4(part.y,part.y,1.0,1.0))
        +dot(d.clear*step(vec4(shade),d.far),vec4(1.0,part.x,part.x,1.0)*vec4(part.y,part.y,1.0,1.0));
    return clamp(seen*1.5/9.0-0.5,0.0,1.0);
}
