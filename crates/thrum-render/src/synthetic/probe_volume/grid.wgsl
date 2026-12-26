// Where the probes of a step stand and which are beside them, shared by the shaders that fill the volume.
//
// Expects `probe_config` and `probe_states`.

const PROBE_STATE_NEW: u32 = 0u;
const PROBE_STATE_ACTIVE: u32 = 1u;
const PROBE_STATE_INACTIVE: u32 = 2u;

fn rem_euclid_i32(a: i32, b: i32) -> i32 {
    let r = a % b;
    return select(r + b, r, r >= 0);
}

fn rem_euclid_vec3(a: vec3<i32>, b: vec3<i32>) -> vec3<i32> {
    return vec3<i32>(rem_euclid_i32(a.x, b.x), rem_euclid_i32(a.y, b.y), rem_euclid_i32(a.z, b.z));
}

// Where in its grid's store a probe is.
fn probe_storage(probe_idx: u32) -> vec3<u32> {
    let local = probe_idx % PROBES_IN_CASCADE;
    let row = local / PROBE_GRID.x;
    return vec3<u32>(local % PROBE_GRID.x, row / PROBE_GRID.z, row % PROBE_GRID.z);
}

// The cell of the world that a probe is in.
fn probe_cell(probe_idx: u32) -> vec3<i32> {
    let origin = probe_config.cascades[probe_idx / PROBES_IN_CASCADE].origin_cell;
    return origin + rem_euclid_vec3(vec3<i32>(probe_storage(probe_idx)) - origin, vec3<i32>(PROBE_GRID));
}

// The probe that stands for a cell of the world that is in its grid.
fn probe_at(cascade_idx: u32, cell: vec3<i32>) -> u32 {
    let at = vec3<u32>(rem_euclid_vec3(cell, vec3<i32>(PROBE_GRID)));
    return ((cascade_idx * PROBE_GRID.y + at.y) * PROBE_GRID.z + at.z) * PROBE_GRID.x + at.x;
}

// One of the six probes beside one, or -1 past the edge of the grid: the four at its own height, then those
// above and below.
fn probe_beside(probe_idx: u32, at: u32) -> i32 {
    let cascade_idx = probe_idx / PROBES_IN_CASCADE;
    let one = 1 - 2 * i32(at & 1u);
    let step = select(select(vec3<i32>(0, one, 0), vec3<i32>(0, 0, one), at < 4u), vec3<i32>(one, 0, 0), at < 2u);
    let cell = probe_cell(probe_idx) + step;
    let within = cell - probe_config.cascades[cascade_idx].origin_cell;
    if any(within < vec3<i32>(0)) || any(within >= vec3<i32>(PROBE_GRID)) {
        return -1;
    }
    return i32(probe_at(cascade_idx, cell));
}

// Whether a probe has its own turn in this step.
fn probe_in_turn(probe_idx: u32) -> bool {
    return (probe_idx + probe_config.schedule.x) % probe_config.schedule.y == 0u;
}
