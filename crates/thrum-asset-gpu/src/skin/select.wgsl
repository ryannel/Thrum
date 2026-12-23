struct FarArgs {
    indices: u32,
    count: atomic<u32>,
    first: u32,
    base: i32,
    start: u32,
}
@group(0) @binding(0) var<storage, read> records: array<FarRecord>;
@group(0) @binding(1) var<storage, read_write> pairs: array<FarPair>;
@group(0) @binding(2) var<storage, read_write> args: array<FarArgs>;
@group(0) @binding(3) var<storage, read_write> history: array<FarRecord>;
struct FarSelection {
    options: vec4<u32>,
    planes: array<vec4<f32>,7>,
}
@group(0) @binding(4) var<uniform> selection: FarSelection;

fn far_visible(item: FarRecord) -> bool {
    if item.clip.y == 0u { return false; }
    let bit = selection.options.x;
    if selection.options.w == 0u {
        return (item.views[bit / 32u] & (1u << (bit % 32u))) != 0u;
    }
    let radius = bitcast<f32>(selection.options.w)*length(item.model[0].xyz);
    for (var k = 0u; k < 7u; k++) {
        if dot(selection.planes[k], item.model[3]) < -radius { return false; }
    }
    return true;
}

// The device executes this exchange only on submission. A skipped view
// issues no dispatch, so its slot retains the older sample.
fn exchange_pose(i: u32, current: FarRecord) -> FarRecord {
    let old = history[i];
    history[i] = current;
    return old;
}

@compute @workgroup_size(64)
fn select_far(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&records) { return; }
    var now = records[i];
    let seen = far_visible(now);
    if !seen { now.clip.y = 0u; }
    let then = exchange_pose(i, now);
    var slot = i;
    if selection.options.y != 0u {
        if !seen { return; }
        slot = atomicAdd(&args[0].count, 1u);
        // Every part of a model draws the same instances.
        for (var part = 1u; part < arrayLength(&args); part++) {
            atomicAdd(&args[part].count, 1u);
        }
    }
    pairs[slot].current = now;
    pairs[slot].previous = then;
    if selection.options.z != 0u { pairs[slot].previous.clip.y = 0u; }
}
