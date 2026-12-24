@group(0) @binding(0) var faces: texture_depth_2d;
@group(0) @binding(1) var<uniform> refresh: LampMapRefresh;
@group(0) @binding(2) var<storage, read_write> maps: DrawnLampMaps;

// Further than any lamp reaches: nothing is in the way.
const LAMP_CLEAR: f32 = 1e9;

// The nearness one face holds at a texel. It is linear across a flat surface, so the slope to
// the nearer neighbour on each axis carries it from the texel's middle to the direction asked for,
// and an edge keeps to the side the direction falls on.
fn nearness(corner: vec2<i32>, side: i32, at: vec2<f32>) -> f32 {
    let texel = clamp(vec2<i32>(floor(at)),vec2(0),vec2(side-1));
    let here = textureLoad(faces,corner+texel,0);
    if here == 0.0 { return 0.0; }
    let part = at-(vec2<f32>(texel)+0.5);
    var value = here;
    for (var axis = 0; axis < 2; axis++) {
        var step = vec2(0);
        step[axis] = 1;
        // The face ends where its neighbour's texels start, so an edge texel has one slope only.
        let after = select(1e9,textureLoad(faces,corner+min(texel+step,vec2(side-1)),0)-here,texel[axis]+1 < side);
        let before = select(1e9,here-textureLoad(faces,corner+max(texel-step,vec2(0)),0),texel[axis] > 0);
        value += part[axis]*select(before,after,abs(after) < abs(before));
    }
    return max(value,0.25*here);
}

@compute @workgroup_size(8,8,1)
fn fold(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.z >= refresh.count.x { return; }
    let row = refresh.maps[id.z];
    let side = i32(refresh.count.y);
    let columns = refresh.count.z;
    let direction = lamp_map_direction((vec2<f32>(id.xy)+0.5-LAMP_MAP_GUTTER)/LAMP_MAP_SIDE);
    let size = abs(direction);
    var axis = 2u;
    if size.x >= size.y && size.x >= size.z { axis = 0u; } else if size.y >= size.z { axis = 1u; }
    let towards = sign(direction[axis]);
    let ahead = size[axis];
    // `LampFaces` in lamp_shadows/drawn.rs places the faces and turns them this way.
    let across = vec2(towards*direction[(axis+2u)%3u],direction[(axis+1u)%3u])/ahead;
    let tile = id.z*6u+axis*2u+select(0u,1u,towards < 0.0);
    let corner = vec2<i32>(vec2(tile%columns,tile/columns))*side;
    let near = nearness(corner,side,vec2(across.x*0.5+0.5,0.5-across.y*0.5)*f32(side));
    let away = select(LAMP_CLEAR,row[2].w/max(near*ahead,1e-12),near > 0.0);
    maps.distances[(u32(row[1].w)*LAMP_MAP_TEXELS+id.y)*LAMP_MAP_TEXELS+id.x] = away;
}
