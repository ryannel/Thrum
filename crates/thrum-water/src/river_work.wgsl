// Stripe counters so an entire draw does not serialize on a single word.
fn river_visit(p:vec2<u32>,work:RiverTrial,transformed:bool) {
    let pixel=p.x+u32(view_aux.viewport_inv_viewport.x)*p.y;
    let col=(p.x+17u*p.y)%RIVER_SHARDS;
    atomicAdd(&river_work[work.steps*RIVER_SHARDS+col],1u);
    atomicAdd(&river_work[(13u+work.reason)*RIVER_SHARDS+col],1u);
    if work.probes>0u {atomicAdd(&river_work[20u*RIVER_SHARDS+col],work.probes);}
    if work.reused>0u {atomicAdd(&river_work[21u*RIVER_SHARDS+col],work.reused);}
    if transformed {atomicAdd(&river_work[22u*RIVER_SHARDS+col],1u);}
    if work.play {atomicAdd(&river_work[23u*RIVER_SHARDS+col],1u);}
    if work.chop {atomicAdd(&river_work[24u*RIVER_SHARDS+col],1u);}
    if work.crossing {atomicAdd(&river_work[25u*RIVER_SHARDS+col],1u);}
    atomicOr(&river_work[RIVER_MASK+(pixel>>5u)],1u<<(pixel&31u));
}
