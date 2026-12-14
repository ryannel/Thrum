struct FarArgs {
    indices: u32,
    count: atomic<u32>,
    first: u32,
    base: i32,
    start: u32,
}
@group(0) @binding(0) var<storage, read> records: array<FarRecord>;
@group(0) @binding(1) var<storage, read_write> pairs: array<FarPair>;
@group(0) @binding(2) var<storage, read_write> args: FarArgs;
@group(0) @binding(3) var<storage, read_write> history: array<FarRecord>;
@group(0) @binding(4) var<uniform> selection: vec4<u32>;

@compute @workgroup_size(64)
fn select_far(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= arrayLength(&records) { return; }
    var now = records[i];
    let then = history[i];
    let seen = (now.views[selection.x / 32u] & (1u << (selection.x % 32u))) != 0u;
    if !seen { now.clip.y = 0u; }
    // Execution, and therefore this write, happens only for submitted views.
    history[i] = now;
    var slot = i;
    if selection.y != 0u {
        if !seen { return; }
        slot = atomicAdd(&args.count, 1u);
    }
    pairs[slot].current = now;
    pairs[slot].previous = then;
    if selection.z != 0u { pairs[slot].previous.clip.y = 0u; }
}
