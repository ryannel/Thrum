// How many blades of each size the picture draws, which is no more than there is room for.
struct GrassDraw { vertices: u32, instances: u32, first_vertex: u32, first_instance: u32 }
@group(0) @binding(0) var<storage, read> counts: array<u32, 8>;
@group(0) @binding(1) var<storage, read_write> draws: array<GrassDraw, 5>;

@compute @workgroup_size(1) fn grass_settled() {
    let room = array<u32, 5>(GRASS_ROOM_0, GRASS_ROOM_1, GRASS_ROOM_2, GRASS_ROOM_3, GRASS_ROOM_4);
    // Strips of five stretches, three, two and one, and then flowers of six petals.
    let corners = array<u32, 5>(11u, 7u, 5u, 3u, 36u);
    for (var size = 0u; size < 5u; size++) {
        draws[size] = GrassDraw(corners[size], min(counts[size], room[size]), 0u, 0u);
    }
}
