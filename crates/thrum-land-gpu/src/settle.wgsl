// How many blades and flowers of each kind the picture draws.
struct GrassDraw { vertices: u32, instances: u32, first_vertex: u32, first_instance: u32 }
@group(0) @binding(0) var<storage, read> kept: array<u32, 8>;
@group(0) @binding(1) var<storage, read_write> draws: array<GrassDraw, 6>;

@compute @workgroup_size(1) fn grass_settled() {
    let room = array<f32, 6>(GRASS_ROOM_0, GRASS_ROOM_1, GRASS_ROOM_2, GRASS_ROOM_3, GRASS_ROOM_4, GRASS_ROOM_5);
    // Strips of five stretches, three, two and one, flowers of six petals and those too small for any.
    let corners = array<u32, 6>(11u, 7u, 5u, 3u, 36u, 6u);
    for (var kind = 0u; kind < 6u; kind++) {
        draws[kind] = GrassDraw(corners[kind], min(kept[kind], u32(room[kind])), 0u, 0u);
    }
}
