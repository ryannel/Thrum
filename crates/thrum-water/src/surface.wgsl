fn displacement_texel(field: texture_2d_array<f32>, texel: vec2<i32>, layer: i32, side: i32, repeat: bool, mip: i32) -> vec4<f32> {
    let edge = vec2(side - 1);
    let at = select(clamp(texel, vec2(0), edge), texel & edge, repeat);
    return textureLoad(field, at, layer, mip)
        + vec4(textureLoad(field, at, layer+4, mip).yzw, 0.0);
}
fn displacement_at(field: texture_2d_array<f32>, uv: vec2<f32>, layer: i32, side: i32, repeat: bool, mip: i32) -> vec4<f32> {
    // Reconstruct each texel before interpolation. A half-precision filtered
    // high component can move the near-plane waterline by several pixels.
    let grid = select(clamp(uv, vec2(0.0), vec2(1.0)), fract(uv), repeat) * f32(side) - 0.5;
    let base = vec2<i32>(floor(grid));
    let f = fract(grid);
    let a = mix(displacement_texel(field, base, layer, side, repeat, mip),
        displacement_texel(field, base + vec2(1, 0), layer, side, repeat, mip), f.x);
    let b = mix(displacement_texel(field, base + vec2(0, 1), layer, side, repeat, mip),
        displacement_texel(field, base + vec2(1, 1), layer, side, repeat, mip), f.x);
    return mix(a,b,f.y);
}
fn cascade_at(point:vec2<f32>,band:u32)->Field {
    let uv=point/water.lengths[band];let layer=i32(band*5u);
    var field=Field(displacement_at(cascades,uv,layer,256,true,WIND_BASE_MIP),textureSampleLevel(cascades,periodic,uv,layer+1,0.0),textureSampleLevel(cascades,periodic,uv,layer+2,0.0));
    field.displacement += vec4(field.velocity.xyz * water.cache[5u+band].w, 0.0);
    return field;
}
fn long_max_level() -> u32 {
    return u32(water.cache[1].w) - 1u;
}
fn long_fade(point: vec2<f32>) -> f32 {
    let reach = 62.5 * water.cache[long_max_level()].z;
    return 1.0 - smoothstep(0.5 * reach, reach, length(point - view.camera_xyz_time.xz));
}
fn long_level(point:vec2<f32>,level:u32)->Field {
    let uv=(point-water.cache[level].xy)/(128.0*water.cache[level].z);let layer=i32(level*5u);
    var result=Field(displacement_at(long_field,uv,layer,128,false,0),textureSampleLevel(long_field,bounded,uv,layer+1,0.0),textureSampleLevel(long_field,bounded,uv,layer+2,0.0));
    result.displacement += vec4(result.velocity.xyz * water.long_covariance[0].w, 0.0);
    // The skirt closes at the mathematical horizon, beyond all resolved waves.
    let fade=long_fade(point);
    return add_field(Field(vec4(0.0),vec4(0.0),vec4(0.0)),result,fade);
}
fn long_lod(point:vec2<f32>,spacing:f32)->f32 {
    let level=clamp(log2(max(max(spacing,1.0),length(point-view.camera_xyz_time.xz)/32.0)),0.0,f32(long_max_level()));
    // Both caches cover this point. Retain the finer resolved waves until
    // the outer part of their overlap, rather than turning them into the
    // coarser level's statistics as soon as that level becomes available.
    return floor(level)+smoothstep(0.5,1.0,fract(level));
}
fn long_at(point:vec2<f32>,spacing:f32)->Field {
    let lod=long_lod(point,spacing);let low=u32(floor(lod));
    let a=long_level(point,low);
    let blend=fract(lod);
    if blend==0.0 { return a; }
    let b=long_level(point,min(low+1u,long_max_level()));
    return add_field(add_field(Field(vec4(0.0),vec4(0.0),vec4(0.0)),a,1.0-blend),b,blend);
}
fn drifting_field(point: vec2<f32>, drift: vec2<f32>, band: u32) -> Field {
    var sample = cascade_at(point, band);
    // Motion vectors track the displaced sheet at its fixed mesh point.
    let bend = sample.slope.zw;
    sample.velocity -= vec4(
        dot(vec2(bend.x, bend.y), drift),
        dot(sample.slope.xy, drift),
        dot(vec2(bend.y, sample.velocity.w), drift),
        0.0);
    return sample;
}

fn transported_field(motion: CascadeMotion, band: u32) -> Field {
    var sample = drifting_field(motion.departure, motion.drift, band);
    if motion.blend < 1.0 {
        let second = drifting_field(motion.second, motion.second_drift, band);
        let renewal = motion.blend_rate * (sample.displacement - second.displacement);
        sample = add_field(add_field(Field(vec4(0.0), vec4(0.0), vec4(0.0)),
            second, 1.0 - motion.blend), sample, motion.blend);
        sample.velocity += renewal;
    }
    return sample;
}

// The height of `transported_field` by itself. Where it may be `slack` metres out, the sampler
// interpolates the packed halves, which takes two reads and not eight.
fn cascade_height(point: vec2<f32>, band: u32, slack: f32) -> f32 {
    let uv = point / water.lengths[band];
    let layer = i32(band * 5u);
    var height = 0.0;
    if slack < 0.0005 {
        height = displacement_at(cascades, uv, layer, 256, true, WIND_BASE_MIP).y;
    } else {
        height = textureSampleLevel(cascades, periodic, uv, layer, 0.0).y
            + textureSampleLevel(cascades, periodic, uv, layer + 4, 0.0).z;
    }
    let age = water.cache[5u + band].w;
    if age != 0.0 { height += age * textureSampleLevel(cascades, periodic, uv, layer + 2, 0.0).y; }
    return height;
}

fn transported_height(motion: CascadeMotion, band: u32, slack: f32) -> f32 {
    let height = cascade_height(motion.departure, band, slack);
    if motion.blend == 1.0 { return height; }
    return mix(cascade_height(motion.second, band, slack), height, motion.blend);
}

fn field_at(point: vec2<f32>, spacing: f32, row: SurfaceRow) -> Field {
    return field_at_with_long(point, spacing, row, true);
}

fn field_at_with_long(point: vec2<f32>, spacing: f32, row: SurfaceRow, include_long: bool) -> Field {
    var f = Field(vec4(0.0), vec4(0.0), vec4(0.0));
    if include_long && row.gains.x > 0.0 {
        f = add_field(f, long_at(point, spacing), row.gains.x);
    }
