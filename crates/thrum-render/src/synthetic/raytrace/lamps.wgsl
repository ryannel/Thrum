@group(1) @binding(16) var<uniform> lamp_maps: LampMaps;
@group(1) @binding(17) var lamp_map_distances: texture_2d_array<f32>;
@group(1) @binding(43) var lamp_map_sampler: sampler;

// How much of a lamp's light reaches this point past what stands round the lamp, filtered over
// three texels. Each texel is compared with the plane of the surface in that texel's own
// direction, so a surface seen at a slant does not shade itself.
fn lamp_seen(index: u32, point: vec3<f32>, normal: vec3<f32>, arrives: vec3<f32>) -> f32 {
    if index >= 256u || all(arrives <= vec3(0.0)) { return 1.0; }
    let map = lamp_maps.lamps[index];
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
    let slope = vec2(
        dot(lamp_map_direction(uv+vec2(1.0/LAMP_MAP_SIDE,0.0)),lit_normal)/height-nearness,
        dot(lamp_map_direction(uv+vec2(0.0,1.0/LAMP_MAP_SIDE)),lit_normal)/height-nearness);
    let texel = LAMP_MAP_GUTTER+uv*LAMP_MAP_SIDE;
    let first = floor(texel-0.5)-1.0;
    let part = texel-0.5-floor(texel-0.5);
    let layer = i32(map.w);
    var seen = 0.0;
    for (var block = 0u; block < 4u; block++) {
        let corner = first+2.0*vec2(f32(block & 1u),f32(block >> 1u));
        let far = textureGather(0,lamp_map_distances,lamp_map_sampler,
            (corner+1.0)/(LAMP_MAP_SIDE+2.0*LAMP_MAP_GUTTER),layer);
        // A gather answers in the order (0,1), (1,1), (1,0), (0,0).
        let x = corner.x+vec4(0.5,1.5,1.5,0.5)-texel.x;
        let y = corner.y+vec4(1.5,1.5,0.5,0.5)-texel.y;
        let clear = select(vec4(0.0),vec4(1.0),far*(nearness+slope.x*x+slope.y*y) >= vec4(0.995));
        let near_x = vec2(select(1.0,1.0-part.x,(block & 1u) == 0u),select(part.x,1.0,(block & 1u) == 0u));
        let near_y = vec2(select(1.0,1.0-part.y,block < 2u),select(part.y,1.0,block < 2u));
        seen += dot(clear,near_x.xyyx*near_y.yyxx);
    }
    return seen/9.0;
}
