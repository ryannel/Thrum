// Paint a page of far ground: what its soils look like at each texel, once and for every picture.
struct GroundTexel { soils: u32, normal: u32, height: f32 }
struct GroundPaint {
    // The world's place of the first texel's corner, and metres to the next.
    corner: vec2<f32>,
    metres: f32,
    // Texels along a side.
    side: u32,
}
@group(0) @binding(0) var<storage, read> texels: array<GroundTexel>;
@group(0) @binding(1) var<uniform> paint: GroundPaint;
@group(0) @binding(2) var painted: texture_storage_2d_array<rgba8unorm, write>;

@compute @workgroup_size(8, 8) fn paint_page(@builtin(global_invocation_id) id: vec3<u32>) {
    if any(id.xy >= vec2(paint.side)) { return; }
    let texel = texels[id.y * paint.side + id.x];
    let at = paint.corner + (vec2<f32>(id.xy) + 0.5) * paint.metres;
    let share = f32((texel.soils >> 16u) & 255u) / 255.0;
    let across = vec2(bitcast<i32>(texel.normal << 16u) >> 16u, bitcast<i32>(texel.normal) >> 16u);
    let leans = vec2<f32>(across) / 32767.0;
    let ground = vec3(leans.x, sqrt(max(1.0 - dot(leans, leans), 0.0025)), leans.y);
    let falls = paint.metres * leans / ground.y;
    let place = GroundPlace(vec3(at.x, texel.height, at.y), ground,
        vec3(paint.metres, -falls.x, 0.0), vec3(0.0, -falls.y, paint.metres));
    let look = ground_meet(vec3(texel.soils & 255u, (texel.soils >> 8u) & 255u, 0u),
        vec3(1.0 - share, share, 0.0), place);
    let normal = normalize(ground - look.bends);
    let colour = clamp(look.colour, vec3(0.0), vec3(1.0));
    // Hardly any ground is metal, so how it varies and how much is metal share the last number.
    let kept = select(look.varies, 1.0, look.metal > 0.5);
    textureStore(painted, id.xy, 0, vec4(sqrt(colour), look.occlusion));
    textureStore(painted, id.xy, 1, vec4(normal.xz * 0.5 + 0.5, look.roughness, kept));
}
