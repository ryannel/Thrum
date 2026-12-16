fn caustic_grid_scale(rung: u32) -> u32 {
    let rung_scale = u32(rung >= HALF_RESOLUTION_START) + u32(rung >= QUARTER_RESOLUTION_START);
    return max(rung_scale, caustic_draw.quality.x);
}

fn caustic_width(scale: u32) -> u32 {
    return (512u >> scale) + 33u;
}

const CAUSTIC_RAY_OFFSETS = array(0u, 545u * 545u, 545u * 545u + 289u * 289u, 545u * 545u + 289u * 289u + 161u * 161u);
