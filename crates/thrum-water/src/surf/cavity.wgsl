// Both phase slices of a cell fit in two words. One fetch supplies
// interpolation and all three derivatives in transect coordinates.
fn cavity_read(p:vec3<u32>)->mat2x4<f32>{
    let cell=p.x+96u*(p.y+48u*p.z);
    let at=arrayLength(&surf_cache)-CAVITY_NODES+cell/6u;
    let node=surf_cache[at];
    let words=array<vec2<u32>,6>(
        node.current.xy,node.current.zw,
        node.previous.xy,node.previous.zw,
        node.film,node.unresolved_throw);
    let pair=words[cell%6u];
    return mat2x4(unpack4x8snorm(pair.x),unpack4x8snorm(pair.y))*(127.*8./126.);
}
