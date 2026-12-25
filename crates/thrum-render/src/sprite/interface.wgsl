// The interface's own shapes over the sprite pass: plates drawn from their distance field, glyphs
// from the coverage page, and pictures that keep the width of their edges. A plate's row carries its
// border's colour in `flash`, its corner radius in `unlit`, its border's width, or minus its blur, in
// `additive`, and how much of a turn is taken from it in `rotation_delta`. A picture's row has the
// edges it keeps in `flash`, in texels from the left, the top, the right and the bottom, and in
// `additive` how many output pixels each of their texels covers.

// The upper bits of a row's sheet name the clip it is drawn inside, a record of the frame table.
const CLIP_SHIFT: u32 = 8u;

@vertex fn vertex_interface(@builtin(vertex_index) index: u32, @builtin(instance_index) instance: u32) -> Vertex {
    return sprite_corner(index, instance, rows[order[instance]].rotation);
}

fn plate_distance(point: vec2<f32>, half_size: vec2<f32>, radius: f32) -> f32 {
    let corner = abs(point) - half_size + radius;
    return length(max(corner, vec2(0.0))) + min(max(corner.x, corner.y), 0.0) - radius;
}

// How much of a clip's inside a pixel is. Its edge is sharp, or fades over so many pixels.
fn inside_clip(name: u32, at: vec2<f32>) -> f32 {
    if name == 0u {
        return 1.0;
    }
    let clip = frames[name];
    let low = vec2<f32>(bitcast<vec2<i32>>(clip.origin));
    let high = vec2<f32>(bitcast<vec2<i32>>(clip.size));
    let half_size = 0.5 * (high - low);
    let distance = plate_distance(at - low - half_size, half_size,
        min(bitcast<f32>(clip.page), min(half_size.x, half_size.y)));
    let fade = bitcast<f32>(clip.tile);
    if fade > 0.0 {
        return smoothstep(0.0, fade, -distance);
    }
    return clamp(0.5 - distance, 0.0, 1.0);
}

// What is left of a plate that a clock's hand sweeps away from the top, all of it at 0.
fn unswept(point: vec2<f32>, share: f32) -> f32 {
    if share <= 0.0 {
        return 1.0;
    }
    let turn = 6.283185307 * min(share, 1.0);
    let hand = vec2(sin(turn), -cos(turn));
    // How far past the hand and past the top the point is, in pixels.
    let past_hand = hand.x * point.y - hand.y * point.x;
    let before_top = -point.x;
    let left = select(max(past_hand, before_top), min(past_hand, before_top), share > 0.5);
    return clamp(0.5 + left, 0.0, 1.0);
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
    return colour * (clamp(0.5 - distance, 0.0, 1.0) * unswept(point, row.rotation_delta));
}

// A picture stretched over its box whose edges keep their width, as nine pieces of it would.
fn sliced(row: SpriteRow, frame: SpriteFrameRecord, input: Vertex) -> vec4<f32> {
    let size = vec2<f32>(frame.size);
    let at = input.texel / input.footprint;
    let whole = size / input.footprint;
    // Edges too wide for the box share it.
    let asked = (row.flash.xy + row.flash.zw) * row.additive;
    let scale = row.additive * min(vec2(1.0), whole / max(asked, vec2(0.0001)));
    let low = row.flash.xy * scale;
    let high = whole - row.flash.zw * scale;
    let stretched = max(high - low, vec2(0.0001)) / max(size - row.flash.xy - row.flash.zw, vec2(0.0001));
    let before = at < low;
    let after = at > high;
    let middle = row.flash.xy + (at - low) / stretched;
    let texel = select(select(middle, size - (whole - at) / scale, after), at / scale, before);
    let footprint = 1.0 / select(stretched, scale, before | after);
    let origin = vec2<f32>(frame.origin);
    let page = i32(frame.page);
    let outside = max(max(-at.x, -at.y), max(at.x - whole.x, at.y - whole.y));
    let kept = clamp(0.5 - outside, 0.0, 1.0);
    let point = clamp(texel, vec2(0.5), size - 0.5);
    if frame.kind == SPRITE_PIXEL && max(footprint.x, footprint.y) <= 1.00001 {
        let coverage = clamp(coverage_coordinate(texel, footprint), vec2(0.5), size - 0.5);
        return kept * filtered(row.sheet, origin + coverage, page, 0.0);
    }
    let lod = clamp(log2(max(footprint.x, footprint.y)), 0.0, SPRITE_MAX_MIP);
    return kept * filtered(row.sheet, origin + point, page, lod);
}

@fragment fn fragment_interface(input: Vertex) -> @location(0) vec4<f32> {
    var row = rows[input.row_index];
    let frame = frames[row.frame];
    let clip = row.sheet >> CLIP_SHIFT;
    row.sheet &= (1u << CLIP_SHIFT) - 1u;
    let kept = inside_clip(clip, input.clip.xy);
    if frame.kind == SPRITE_PLATE {
        return kept * plate(row, input);
    }
    if frame.kind == SPRITE_GLYPH {
        // A glyph is drawn at the size it was made for, texel on pixel. Its shadow is small and
        // stretched, and a letter that grows or shrinks on its way is too, so those are filtered,
        // inside their own tile.
        let limit = vec2<f32>(frame.size);
        var coverage: f32;
        if abs(input.footprint.x - 1.0) < 0.001 {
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
        return vec4(row.tint.rgb, 1.0) * (row.tint.a * coverage * kept);
    }
    if row.additive > 0.0 {
        let texel = sliced(row, frame, input);
        return vec4(texel.rgb * row.tint.rgb, texel.a) * (row.tint.a * kept);
    }
    let texel = source(row, frame, input);
    return vec4(texel.rgb * row.tint.rgb, texel.a) * (row.tint.a * kept);
}
