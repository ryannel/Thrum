// Physical Fourier amplitudes: unnormalized positive-sign transforms.
struct Bin { physical: vec4<f32>, clock: vec4<u32> }
struct Long { physical: vec4<f32>, rate: vec4<f32> }
struct Query { point: vec2<f32> }
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> modes: array<Bin>;
@group(0) @binding(2) var<storage, read> components: array<Long>;
@group(0) @binding(3) var<storage, read> queries: array<Query>;
@group(0) @binding(4) var<storage, read_write> a: array<vec2<f32>>;
@group(0) @binding(5) var<storage, read_write> b: array<vec2<f32>>;
@group(0) @binding(6) var<storage, read_write> field: array<Field>;
@group(0) @binding(8) var<storage, read_write> long_field: array<Field>;
@group(0) @binding(9) var<storage, read> twiddles: array<vec2<f32>>;
@group(0) @binding(10) var<storage, read> forcing_power: array<vec2<f32>>;
const TAU: f32 = 6.283185307179586;
const N: u32 = 256u;
const PIXELS: u32 = 65536u;
const PACKED_CHANNELS: u32 = 6u;
fn mul(x: vec2<f32>, y: vec2<f32>) -> vec2<f32> {
    return vec2(x.x*y.x-x.y*y.y, x.x*y.y+x.y*y.x);
}
fn fourier(bin: Bin, patch_length: f32) -> array<vec2<f32>, 11> {
    let k = bin.physical.xy;
    let magnitude = length(k);
    if magnitude == 0.0 { return array<vec2<f32>, 11>(); }
    // Unsigned multiplication is modulo 2^32: phase precision is independent of uptime.
    let turns = bin.clock.x * p.time.x;
    let phase = bin.physical.w - f32(turns) * (TAU / 4294967296.0)
        + (k.x+k.y) * patch_length / 512.0;
    let h = 0.5 * bin.physical.z * vec2(cos(phase), sin(phase));
    let omega = f32(bin.clock.x) * TAU / 1024.0;
    let ih = vec2(-h.y, h.x);
    return array(
        ih * (k.x/magnitude), h, ih * (k.y/magnitude), ih * k.x, ih * k.y,
        h * (-k.x*k.x/magnitude), h * (-k.x*k.y/magnitude), h * (-k.y*k.y/magnitude),
        h * (omega*k.x/magnitude), ih * -omega, h * (omega*k.y/magnitude),
    );
}
fn opposite_mode(band: u32, xy: u32) -> u32 {
    return band*PIXELS + ((N-xy/N)%N)*N + (N-xy%N)%N;
}
fn forcing_mode(index: u32) -> Bin {
    var mode = modes[index];
    let powers = forcing_power[index];
    mode.physical.z = sqrt(mix(powers.x, powers.y, p.physical.w));
    return mode;
}
@compute @workgroup_size(64)
fn evolve(@builtin(global_invocation_id) id: vec3<u32>) {
    let band = dispatch_band(id.x/PIXELS, p.time.w);
    let xy = id.x%PIXELS;
    evolve_pair(band, xy, modes[band*PIXELS+xy], modes[opposite_mode(band, xy)]);
}
@compute @workgroup_size(64)
fn evolve_forcing(@builtin(global_invocation_id) id: vec3<u32>) {
    let band = dispatch_band(id.x/PIXELS, p.time.w);
    let xy = id.x%PIXELS;
    evolve_pair(band, xy, forcing_mode(band*PIXELS+xy), forcing_mode(opposite_mode(band, xy)));
}
fn evolve_pair(band: u32, xy: u32, mode: Bin, opposite: Bin) {
    let positive = fourier(mode, p.lengths[band]);
    let negative = fourier(opposite, p.lengths[band]);
    for (var pair = 0u; pair < PACKED_CHANNELS; pair++) {
        let first = 2u * pair;
        let f = positive[first] + vec2(negative[first].x, -negative[first].y);
        var g = vec2(0.0);
        if first + 1u < 11u {
            let second = first + 1u;
            g = positive[second] + vec2(negative[second].x, -negative[second].y);
        }
        // Each field is Hermitian, so IFFT(F + iG) yields f in x and g in y.
        a[(band*PACKED_CHANNELS+pair)*PIXELS+xy] = f + vec2(-g.y, g.x);
    }
}
var<workgroup> values: array<vec2<f32>,256>;
fn transform(lane: u32) {
    for(var width=2u; width<=N; width*=2u) {
        let half = width/2u;
        let offset = lane%half;
        let first = (lane/half)*width + offset;
        var u = vec2(0.0); var v = vec2(0.0);
        if lane<128u {
            u=values[first]; v=mul(values[first+half],twiddles[offset*(N/width)]);
        }
        workgroupBarrier();
        if lane<128u { values[first]=u+v; values[first+half]=u-v; }
        workgroupBarrier();
    }
}
@compute @workgroup_size(256)
fn rows(@builtin(local_invocation_index) lane: u32, @builtin(workgroup_id) group: vec3<u32>) {
    let channel_index = dispatch_band(group.y/PACKED_CHANNELS, p.time.w)*PACKED_CHANNELS
        + group.y%PACKED_CHANNELS;
    let reversed = reverseBits(lane)>>24u;
    values[reversed]=a[channel_index*PIXELS+group.x*N+lane];
    workgroupBarrier(); transform(lane);
    b[channel_index*PIXELS+group.x*N+lane]=values[lane];
}
@compute @workgroup_size(256)
fn columns(@builtin(local_invocation_index) lane: u32, @builtin(workgroup_id) group: vec3<u32>) {
    let channel_index = dispatch_band(group.y/PACKED_CHANNELS, p.time.w)*PACKED_CHANNELS
        + group.y%PACKED_CHANNELS;
    let reversed = reverseBits(lane)>>24u;
    values[reversed]=b[channel_index*PIXELS+lane*N+group.x];
    workgroupBarrier(); transform(lane);
    a[channel_index*PIXELS+lane*N+group.x]=values[lane];
}
fn channel(band: u32, c: u32, i: u32) -> f32 {
    return a[(band*PACKED_CHANNELS+c/2u)*PIXELS+i][c%2u];
}
@compute @workgroup_size(64)
fn unpack(@builtin(global_invocation_id) id: vec3<u32>) {
    let band=dispatch_band(id.x/PIXELS,p.time.w); let pixel=id.x%PIXELS;
    let i=band*PIXELS+pixel;
    let dx=channel(band,5u,pixel); let cross=channel(band,6u,pixel); let dz=channel(band,7u,pixel);
    let jac=(1.0+dx)*(1.0+dz)-cross*cross;
    let sx=channel(band,3u,pixel); let sz=channel(band,4u,pixel);
    field[i]=Field(vec4(channel(band,0u,pixel),channel(band,1u,pixel),channel(band,2u,pixel),jac),
        vec4(sx,sz,dx,cross),vec4(channel(band,8u,pixel),channel(band,9u,pixel),channel(band,10u,pixel),dz));
}
@compute @workgroup_size(64)
fn long_waves(@builtin(global_invocation_id) id: vec3<u32>) {
    let i=id.x;
    if i<4096u {
        if i<p.time.z { long_field[i]=sample_long(queries[i].point,1e20); }
        else { long_field[i]=Field(vec4(0.0),vec4(0.0),vec4(0.0)); }
        return;
    }
    let cache=i-4096u; if cache>=8u*128u*128u { return; }
    let level=cache/(128u*128u); let xy=cache%(128u*128u); let info=p.levels[level];
    let point=info.xy+(vec2(f32(xy%128u),f32(xy/128u))+0.5)*info.z;
    long_field[i]=forward_long(point,info.w);
}
