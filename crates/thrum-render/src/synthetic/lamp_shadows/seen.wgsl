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
    var fars: array<vec4<f32>,4>;
    var clears: array<vec4<f32>,4>;
    // How far off the furthest thing is that shades the point.
    var shade = 0.0;
    for (var block = 0u; block < 4u; block++) {
        let corner = first+2.0*vec2(f32(block & 1u),f32(block >> 1u));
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
        let shades = far*(1.0-clear);
        shade = max(shade,max(max(shades.x,shades.y),max(shades.z,shades.w)));
        fars[block] = far;
        clears[block] = clear;
    }
    if shade == 0.0 { return 1.0; }
    var seen = 0.0;
    for (var block = 0u; block < 4u; block++) {
        let near_x = vec2(select(1.0,1.0-part.x,(block & 1u) == 0u),select(part.x,1.0,(block & 1u) == 0u));
        let near_y = vec2(select(1.0,1.0-part.y,block < 2u),select(part.y,1.0,block < 2u));
        seen += dot(clears[block]*step(vec4(shade),fars[block]),near_x.xyyx*near_y.yyxx);
    }
    return clamp(seen*1.5/9.0-0.5,0.0,1.0);
}
