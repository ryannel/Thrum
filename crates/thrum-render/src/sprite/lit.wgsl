
// The lit variant of the sprite draw (RENDER-2D mechanism 10): the one sprite
// shading, multiplied in scene-linear light by the light buffer at this pixel.
// An unlit row keeps its own colours. Only a lit scene's pipelines use this entry.
@group(0) @binding(13) var light_buffer: texture_2d<f32>;

fn lit_colour(colour: vec4<f32>, row_index: u32, position: vec4<f32>) -> vec4<f32> {
    let unlit = rows[row_index].unlit;
    // The buffer covers the view at any scale, so the output pixel's place in the
    // view addresses it. The light is smooth, so it is filtered.
    let extent = round(2.0 * (view.pixels_per_unit / view.clip_per_world));
    let light = textureSampleLevel(light_buffer, filtering, position.xy / extent, 0.0).rgb;
    return vec4(colour.rgb * mix(light, vec3(1.0), unlit), colour.a);
}

@fragment fn fragment_lit(input: Vertex) -> @location(0) vec4<f32> {
    return lit_colour(sprite_colour(input), input.row_index, input.clip);
}
