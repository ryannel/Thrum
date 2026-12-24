// The interface's own shapes over the sprite pass: plates drawn from their distance field, and
// glyphs from the coverage page. A plate's row carries its border's colour in `flash`, its
// corner radius in `unlit` and its border's width, or minus its blur, in `additive`.

fn plate_distance(point: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let corner = abs(point) - half_size + radius;
    return length(max(corner, vec2(0.0))) + min(max(corner.x, corner.y), 0.0) - radius;
}

fn plate(row: SpriteRow, input: Vertex) -> vec4<f32> {
    let point = (input.texel - 0.5) / input.footprint;
    let blur = max(-row.additive, 0.0);
    let half_size = 0.5 / input.footprint - blur;
    let radius = min(row.unlit, min(half_size.x, half_size.y));
    let distance = plate_distance(point, half_size, radius);
    let fill = vec4(row.tint.rgb * row.tint.a, row.tint.a);
    if blur > 0.0 {
        let falloff = clamp(0.5 - 0.5 * distance / blur, 0.0, 1.0);
        return fill * (falloff * falloff * (3.0 - 2.0 * falloff));
    }
    let edge = vec4(row.flash.rgb * row.flash.a, row.flash.a);
    let rim = edge + fill * (1.0 - edge.a);
    let inside = clamp(0.5 - distance - row.additive, 0.0, 1.0);
    let colour = select(fill, mix(rim, fill, inside), row.additive > 0.0);
    return colour * clamp(0.5 - distance, 0.0, 1.0);
}

@fragment fn fragment_interface(input: Vertex) -> @location(0) vec4<f32> {
    let row = rows[input.row_index];
    let frame = frames[row.frame];
    if frame.kind == SPRITE_PLATE {
        return plate(row, input);
    }
    if frame.kind == SPRITE_GLYPH {
        // A glyph is drawn at the size it was made for, texel on pixel. Its shadow is small and
        // stretched, so that one is filtered, inside its own tile.
        let limit = vec2<f32>(frame.size);
        var coverage: f32;
        if input.footprint.x > 0.999 {
            let texel = vec2<i32>(clamp(floor(input.texel), vec2(0.0), limit - 1.0));
            coverage = nearest(row.sheet, vec2<i32>(frame.origin) + texel, 0).r;
            // Blended in linear light a pale letter spreads and a dark one thins, so its edge is
            // drawn in or let out until both have the strokes the font was drawn with.
            let light = dot(row.tint.rgb, vec3(0.2126, 0.7152, 0.0722));
            coverage = pow(coverage, mix(0.7, 1.3, light));
        } else {
            let texel = clamp(input.texel, vec2(0.5), limit - 0.5);
            coverage = filtered(row.sheet, vec2<f32>(frame.origin) + texel, 0, 0.0).r;
        }
        return vec4(row.tint.rgb, 1.0) * (row.tint.a * coverage);
    }
    return sprite_colour(input);
}
