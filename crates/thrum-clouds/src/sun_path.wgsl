@group(0) @binding(0) var<uniform> p:Params;
@group(0) @binding(1) var columns:texture_2d_array<f32>;
@group(0) @binding(2) var optical:texture_2d_array<f32>;
@group(0) @binding(3) var product:texture_storage_2d_array<rgba16float,write>;
@group(0) @binding(4) var near_path:texture_2d_array<f32>;
@group(0) @binding(5) var middle_path:texture_2d_array<f32>;
@group(0) @binding(6) var far_path:texture_2d_array<f32>;
@group(0) @binding(7) var ground_field:texture_storage_2d<rgba16float,write>;
struct Mapping {region:vec4<f32>,plane_drift:vec4<f32>,path_border:vec4<f32>,far_value:vec4<f32>,near:vec4<f32>,middle:vec4<f32>};
@group(0) @binding(8) var<storage,read_write> mapping:Mapping;
@group(0) @binding(9) var shape_noise: texture_3d<f32>;
@group(0) @binding(10) var noise_sampler: sampler;

fn smooth_unit(x:f32)->f32 {let a=clamp(x,0.0,1.0);return a*a*(3.0-2.0*a);}
fn bilinear(field:texture_2d_array<f32>,coordinate:vec2<f32>,level:i32)->vec4<f32> {
    let dimensions=vec2<i32>(textureDimensions(field));
    let q=coordinate-0.5;let lo=vec2<i32>(floor(q));let f=fract(q);
    let a=textureLoad(field,clamp(lo,vec2<i32>(0),dimensions-1),level,0);
    let b=textureLoad(field,clamp(lo+vec2<i32>(1,0),vec2<i32>(0),dimensions-1),level,0);
    let c=textureLoad(field,clamp(lo+vec2<i32>(0,1),vec2<i32>(0),dimensions-1),level,0);
    let d=textureLoad(field,clamp(lo+vec2<i32>(1),vec2<i32>(0),dimensions-1),level,0);
    return mix(mix(a,b,f.x),mix(c,d,f.x),f.y);
}
@group(0) @binding(11) var<storage, read> weather_profiles: array<u32>;
@group(0) @binding(12) var<storage, read> weather_volume: WeatherVolumeView;

fn density(point: vec3<f32>, footprint: f32) -> f32 {
    let uv = point / 6400.0 + vec3(p.erosion.y, 0.0, p.erosion.z);
    let threshold = weather_threshold(point, shape_noise, noise_sampler, p.puff_noise, p.volume.z, p.erosion.x, false);
    return procedural_density(point, footprint, p.weather, shape_noise, noise_sampler,
        uv, p.bank_noise, p.physical.w, p.erosion.x, p.volume.xy, threshold).x;
}

@compute @workgroup_size(8,8)
fn path(@builtin(global_invocation_id) id:vec3<u32>) {
    if id.x>=u32(p.origin.w) || id.y>=p.rows.y {return;}
    let row=(p.rows.x+id.y)%u32(p.origin.w);
    let xy=(vec2<f32>(f32(id.x),f32(row))+0.5)*p.origin.z;
    let dh=(p.physical.y-p.physical.x)/f32(p.rows.z-1u);
    var tau=0.0;var packed=vec4<f32>(0.0);
    let sparse = weather_volume.far_index.x != 0u;
    let left = vec3(p.volume.x, 0.0, p.volume.y);
    let start = vec3(xy.x, p.physical.x, xy.y) + p.direction.xyz * ((p.physical.y - p.physical.x) / p.direction.y);
    var distance = 0.0;
    var occupied_until = 0.0;
    // The coarse light texel spans a bundle of rays. Resolve smaller
    // features along each ray, then blend neighbouring rays at lookup.
    let footprint = p.erosion.w * 0.60;
    let sample_width = clamp(footprint * 0.60, 45.0, 180.0);
    for(var slice=0u;slice<p.rows.z;slice++) {
        if sparse && slice > 0u {
            let end = f32(slice) * dh / p.direction.y;
            while distance < end {
                if distance >= occupied_until {
                    let span = weather_ray_interval(start - p.direction.xyz * distance + left, -p.direction.xyz, p.bank_noise.w);
                    occupied_until = distance + span.y;
                    if span.x > 0.25 {
                        distance += span.x;
                        if distance >= end { break; }
                    }
                    if span.x == span.y { continue; }
                }
                let width = min(min(end, occupied_until) - distance, sample_width);
                if width <= 0.0 { break; }
                let point = start - p.direction.xyz * (distance + 0.5 * width);
                tau += density(point, footprint) * width;
                distance += width;
            }
            // Sparse traversal only indexes procedural weather. Integrate every
            // placed shape over the complete height slice, including skipped bins.
            let midpoint = start - p.direction.xyz * (end - 0.5 * dh / p.direction.y);
            tau += placed_sun_depth(midpoint, dh);
        } else if slice>0u {
            // Stored height nodes are not integration steps. At low Sun their
            // ray intervals are long enough to skip whole shape-noise lobes.
            // Fixed ray-length steps and a fractional tail keep the integral
            // continuous as a change of solar angle adds or removes a step.
            let spacing = p.direction.y * 40.0;
            let steps = u32(ceil(dh / spacing));
            for (var j = 0u; j < steps; j++) {
                let start = f32(j) * spacing;
                let sub = max(0.0, min(spacing, dh - start));
                let height = p.physical.y - (f32(slice - 1u) * dh + start + 0.5 * sub);
                let offset=p.direction.xz*(height-p.physical.x)/p.direction.y;
                tau+=density(vec3<f32>(xy.x+offset.x,height,xy.y+offset.y),p.erosion.w)*sub/p.direction.y;
                tau += placed_sun_depth(vec3(xy.x + offset.x, height, xy.y + offset.y), sub);
            }
        }
        packed[slice%4u]=min(65504.0,tau);
        if slice%4u==3u {textureStore(product,vec2<i32>(i32(id.x),i32(row)),i32(slice/4u),packed);}
    }
}
fn ground_tau(field:texture_2d_array<f32>,point:vec2<f32>,level:u32)->f32 {
    let m=p.weather[level];let coordinate=(point-m.xy)/m.z;
    return bilinear(field,coordinate,i32(u32(m.w)/4u-1u)).w;
}
@compute @workgroup_size(8,8)
fn ground(@builtin(global_invocation_id) id:vec3<u32>) {
    if any(id.xy>=vec2<u32>(u32(p.origin.w))) {return;}
    let half=u32(p.origin.w)/2u;let tile=id.xy/half;let local=id.xy%half;
    if all(tile==vec2<u32>(1u)) {textureStore(ground_field,vec2<i32>(id.xy),vec4<f32>(0.0));return;}
    let level=select(tile.x,2u,tile.y==1u);let m=p.weather[level];
    let point=m.xy+(vec2<f32>(local)+0.5)*m.z*p.physical.x/f32(half);
    var tau=0.0;
    if level==0u {tau=ground_tau(near_path,point,0u);}else if level==1u {tau=ground_tau(middle_path,point,1u);}else{tau=ground_tau(far_path,point,2u);}
    textureStore(ground_field,vec2<i32>(id.xy),vec4<f32>(tau,0.0,0.0,0.0));
}
var<workgroup> sums:array<f32,256>;
@compute @workgroup_size(256)
fn far(@builtin(local_invocation_index) lane:u32) {
    let size=textureDimensions(far_path);let layers=textureNumLayers(far_path);
    var sum=0.0;
    for(var i=lane;i<size.x*size.y;i+=256u) {sum+=exp(-textureLoad(far_path,vec2<i32>(i32(i%size.x),i32(i/size.x)),i32(layers)-1,0).w);}
    sums[lane]=sum;workgroupBarrier();
    for(var step=128u;step>0u;step/=2u) {if lane<step {sums[lane]+=sums[lane+step];}workgroupBarrier();}
    if lane==0u {mapping.far_value.x=-log(max(1e-30,sums[0]/f32(size.x*size.y)));}
}
