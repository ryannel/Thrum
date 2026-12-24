const FILTER_REACH: f32 = 1.5;

// How much of a lamp's light reaches this point past what stands round the lamp, filtered over
// three texels. Each texel is compared with the plane of the surface in that texel's own
// direction, so a surface seen at a slant does not shade itself. The edge softens on its lit side
// only: past the middle of the filter a texel sees round the foot of a wall into the next room.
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
    // The square folds along its middle lines, so the plane slopes otherwise on each side.
    let reach = FILTER_REACH/LAMP_MAP_SIDE;
    let after = (vec2(dot(lamp_map_direction(uv+vec2(reach,0.0)),lit_normal),
        dot(lamp_map_direction(uv+vec2(0.0,reach)),lit_normal))/height-nearness)/FILTER_REACH;
    let before = (nearness-vec2(dot(lamp_map_direction(uv-vec2(reach,0.0)),lit_normal),
        dot(lamp_map_direction(uv-vec2(0.0,reach)),lit_normal))/height)/FILTER_REACH;
    let texel = LAMP_MAP_GUTTER+uv*LAMP_MAP_SIDE;
    let first = floor(texel-0.5)-1.0;
    let part = texel-0.5-floor(texel-0.5);
    let layer = u32(map.w);
    var seen = 0.0;
    for (var block = 0u; block < 4u; block++) {
        let corner = first+2.0*vec2(f32(block & 1u),f32(block >> 1u));
        let far = lamp_map_block(corner,layer);
        // A gather answers in the order (0,1), (1,1), (1,0), (0,0).
        let x = corner.x+vec4(0.5,1.5,1.5,0.5)-texel.x;
        let y = corner.y+vec4(1.5,1.5,0.5,0.5)-texel.y;
        let plane = nearness+x*select(vec4(before.x),vec4(after.x),x > vec4(0.0))
            +y*select(vec4(before.y),vec4(after.y),y > vec4(0.0));
        let clear = select(vec4(0.0),vec4(1.0),far*plane >= vec4(0.995));
        let near_x = vec2(select(1.0,1.0-part.x,(block & 1u) == 0u),select(part.x,1.0,(block & 1u) == 0u));
        let near_y = vec2(select(1.0,1.0-part.y,block < 2u),select(part.y,1.0,block < 2u));
        seen += dot(clear,near_x.xyyx*near_y.yyxx);
    }
    return clamp(seen*2.0/9.0-1.0,0.0,1.0);
}
