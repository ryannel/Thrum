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

// Four adjacent row-pairs give all eight rest coordinates. This is
// independent of the distance read until an actual hit is known.
fn cavity_pair(p:vec3<u32>)->vec2<f32>{
    let i=p.x+96u*(p.y+49u*p.z);
    let at=arrayLength(&surf_cache)-CAVITY_NODES+96u*48u*64u/6u+i/12u;
    let node=surf_cache[at];
    let words=array<vec4<u32>,3>(node.current,node.previous,vec4(node.film,node.unresolved_throw));
    return unpack2x16snorm(words[(i%12u)/4u][i%4u]);
}
fn cavity_labels(p:vec3<u32>)->mat2x4<f32>{
    let a=vec3(0u,1u,0u);
    let b=vec3(0u,0u,1u);
    return mat2x4(vec4(cavity_pair(p),cavity_pair(p+a)),
        vec4(cavity_pair(p+b),cavity_pair(p+a+b)));
}
