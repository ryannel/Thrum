// What blades and flowers there is room for. Every tile first says how many it wants, by rings of
// distance. Then it is settled for the whole picture how many of them there are, so that distance and
// rank decide what is drawn, and never which group of the device came first.
struct GrassFit {
    // Of the blades and of the flowers that are wanted, how many there are.
    blades: f32,
    flowers: f32,
    // How far off the last tile with grass lies, and the last flower that has petals.
    reach: f32,
    petals: f32,
    // How far off blades are still drawn in five stretches, in three and in two.
    strips: vec3<f32>,
}
struct GrassTally {
    // How many of each kind the picture has.
    kept: array<atomic<u32>, 8>,
    fit: GrassFit,
    // Tiles in each ring that want any, their blades and their flowers.
    tiles: array<atomic<u32>, GRASS_RINGS>,
    blades: array<atomic<u32>, GRASS_RINGS>,
    flowers: array<atomic<u32>, GRASS_RINGS>,
}

// Rings are a thirteenth wider each than the one before.
fn grass_ring(away: f32) -> u32 {
    let ring = 9.0 * (log2(max(away / grass.near, 1e-3)) + 2.0);
    return u32(clamp(ring, 0.0, f32(GRASS_RINGS) - 1.0));
}
fn grass_ring_start(ring: u32) -> f32 {
    return select(grass.near * exp2(f32(ring) / 9.0 - 2.0), 0.0, ring == 0u);
}

@compute @workgroup_size(1) fn grass_fits() {
    var fit = GrassFit(1.0, 1.0, grass.reach, grass.reach, vec3(grass.reach));
    var tiles = 0.0;
    var blades = 0.0;
    var flowers = 0.0;
    for (var ring = 0u; ring < GRASS_RINGS; ring++) {
        let more = f32(atomicLoad(&tally.tiles[ring]));
        if tiles + more > GRASS_TILES {
            // There are more tiles the farther out, so no more than this share of them comes first.
            fit.reach = mix(grass_ring_start(ring), grass_ring_start(ring + 1u), (GRASS_TILES - tiles) / more);
            tiles = GRASS_TILES;
            blades += f32(atomicLoad(&tally.blades[ring]));
            flowers += f32(atomicLoad(&tally.flowers[ring]));
            break;
        }
        tiles += more;
        blades += f32(atomicLoad(&tally.blades[ring]));
        flowers += f32(atomicLoad(&tally.flowers[ring]));
    }
    // Drawn in one stretch each, all of them have room. A tile has no more than its share and one.
    fit.blades = min((GRASS_ROOM_3 - tiles) / max(blades, 1.0), 1.0);
    // Which tiles keep a flower falls out evenly, but not to the last one.
    fit.flowers = min(0.96 * GRASS_ROOM_5 / max(flowers, 1.0), 1.0);
    let rooms = vec4(GRASS_ROOM_0, GRASS_ROOM_1, GRASS_ROOM_2, 0.96 * GRASS_ROOM_4);
    var wanted = vec4(0.0);
    var ends = vec4(grass.reach);
    for (var ring = 0u; ring < GRASS_RINGS; ring++) {
        let most = f32(atomicLoad(&tally.blades[ring])) * fit.blades + f32(atomicLoad(&tally.tiles[ring]));
        wanted += vec4(vec3(most), f32(atomicLoad(&tally.flowers[ring])) * fit.flowers);
        ends = select(ends, min(ends, vec4(grass_ring_start(ring))), wanted > rooms);
    }
    fit.strips = ends.xyz;
    fit.petals = ends.w;
    tally.fit = fit;
}
