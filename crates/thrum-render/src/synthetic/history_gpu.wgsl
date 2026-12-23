// Retain the exact transform of a submitted render sample in physical draw order.
@group(0) @binding(0) var<storage, read> instances: array<InstanceRecord>;
@group(0) @binding(1) var<storage, read_write> history: array<HistoryRecord>;
@group(0) @binding(2) var<uniform> serials: Serials;

@compute @workgroup_size(HISTORY_WORKGROUP)
fn publish(@builtin(global_invocation_id) invocation: vec3<u32>) {
    let physical = invocation.x;
    if physical >= arrayLength(&instances) { return; }
    let instance = instances[physical];
    if instance.ids.w == 0u { return; }
    history[physical].current = presented_model(physical);
    history[physical].identity = vec4(
        instance.ids.x, instance.ids.w, serials.current_lo, serials.current_hi);
}
