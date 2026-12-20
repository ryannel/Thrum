// Five intervals per doubling in the 40-layer near field. The offset
// D / (2^8 - 1) gives a finite first interval and keeps the join at D.
const VOLUME_OCTAVES = 8.0;
const VOLUME_OFFSET = VOLUME_NEAR_DISTANCE / (exp2(VOLUME_OCTAVES) - 1.0);

fn volume_grid_distance(layer: u32, layers: u32) -> f32 {
    let near = layers / 2u;
    if layer <= near {
        let t = f32(layer) / f32(near);
        if VOLUME_PARTICIPATING {
            return VOLUME_OFFSET * (exp2(VOLUME_OCTAVES * t) - 1.0);
        }
        return VOLUME_NEAR_DISTANCE * t * t;
    }
    let t = f32(layer - near) / f32(layers - near);
    return VOLUME_NEAR_DISTANCE + (32000.0 - VOLUME_NEAR_DISTANCE) * t * t;
}

fn volume_grid_coordinate(distance: f32, layers: u32) -> f32 {
    let near = layers / 2u;
    if distance <= VOLUME_NEAR_DISTANCE {
        if VOLUME_PARTICIPATING {
            return log2(1.0 + distance / VOLUME_OFFSET) * (f32(near) / VOLUME_OCTAVES);
        }
        return sqrt(distance / VOLUME_NEAR_DISTANCE) * f32(near);
    }
    let t = sqrt((distance - VOLUME_NEAR_DISTANCE) / (32000.0 - VOLUME_NEAR_DISTANCE));
    return f32(near) + t * f32(layers - near);
}

fn volume_distance(layer: u32) -> f32 {
    return volume_grid_distance(layer, VOLUME_INTERVALS);
}

fn volume_coordinate(distance: f32) -> f32 {
    return volume_grid_coordinate(distance, VOLUME_INTERVALS);
}
