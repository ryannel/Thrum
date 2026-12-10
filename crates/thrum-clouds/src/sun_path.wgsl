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
@group(0) @binding(13) var<storage, read_write> clear_columns: array<u32>;

fn density(point: vec3<f32>, footprint: f32) -> f32 {
    if WEATHER_SHARED_KEYS && weather_volume.far_index.x != 0u && !weather_may_have_deck(point.y, p.bank_noise.w) {
        let thresholds = plume_coarse_thresholds(point, shape_noise, noise_sampler, p.puff_noise, p.volume.z, footprint);
        let volume_point = point + vec3(p.volume.x, 0.0, p.volume.y);
        let single_key = false;
        let heap = weather_heaped_key(volume_point, thresholds, single_key);
        var far = 0.0;
        if heap.y < 1.0 && weather_formation_walk() {
            far = weather_far_heaped_key(volume_point, footprint, thresholds, single_key);
        }
        return heap.x + far * (1.0 - heap.y);
    }
    let uv = point / 6400.0 + vec3(p.erosion.y, 0.0, p.erosion.z);
    var thresholds = vec2(0.0);
    if WEATHER_SHARED_KEYS {
        thresholds = plume_thresholds(point, shape_noise, noise_sampler, p.puff_noise, p.volume.z, footprint);
    } else {
        thresholds.x = weather_threshold(point, shape_noise, noise_sampler, p.puff_noise, p.volume.z, p.erosion.x, false);
    }
    return procedural_density(point, footprint, p.weather, shape_noise, noise_sampler,
        uv, p.bank_noise, p.physical.w, p.erosion.x, p.volume.xy, thresholds).x;
}

// The distant index needs no volume filter apron along segments that
// cannot reach any of the moving density windows.
fn sun_path_apron(start: vec3<f32>, end: vec3<f32>) -> f32 {
    let lo = min(start.xz, end.xz);
    let hi = max(start.xz, end.xz);
    for (var index = 0u; index < weather_volume.grid.w; index++) {
        let level = weather_volume.levels[index].metres;
        let outer = level.xy + f32(weather_volume.grid.x) * level.z;
        if all(lo <= outer) && all(hi >= level.xy) {
            return weather_volume.far_grid.w;
        }
    }
    return 0.0;
}

// The coarse levels cover every distance, so their filter margin follows
// the level that contributes at each span's start.
fn sun_path_span(point: vec3<f32>, apron: f32) -> vec2<f32> {
    let margin = select(apron, weather_apron(point), !weather_formation_walk());
    return weather_ray_interval_with_apron(point, -p.direction.xyz, p.bank_noise.w, margin);
}

@compute @workgroup_size(32,1)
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
    let high_sun = smooth_unit((p.direction.y - 0.35) / 0.20);
    let sample_width = clamp(footprint * mix(0.60, 1.75, high_sun),
                             mix(45.0, 160.0, high_sun), mix(180.0, 720.0, high_sun));
    // At high Sun, a fine stored height interval is narrower than the
    // filtered middle and far samples. Reuse an occupied sample across
    // those boundaries, retaining the original integration at low Sun.
    let slice_width = dh / p.direction.y;
    let ray_end = (p.physical.y - p.physical.x) / p.direction.y;
    let width_limit = mix(slice_width, sample_width, high_sun);
    let deckless = max(p.bank_noise.w, max(weather_volume.far_decks.x, weather_volume.far_decks.y)) == 0.0;
    let share_sample = width_limit > slice_width && deckless;
    let tail = start - p.direction.xyz * ray_end;
    let placed = sun_path_placed(start, tail);
    let at = vec2<i32>(i32(id.x), i32(row));
    let slot = row * u32(p.origin.w) + id.x;
    var apron = weather_volume.far_grid.w;
    if sparse && deckless && high_sun == 1.0 {
        apron = sun_path_apron(start + left, tail + left);
    }
    if sparse && deckless {
        // Check the union of both published keys before writing the column.
        // A retained clear column is valid even after the window moves:
        // there is no position-dependent payload to carry into its new ray.
        let last = f32(p.rows.z - 1u) * dh / p.direction.y;
        while distance < last {
            let span = sun_path_span(start - p.direction.xyz * distance + left, apron);
            occupied_until = distance + span.y;
            if span.x > 0.25 { distance += span.x; }
            if span.x != span.y { break; }
        }
        if distance >= last && !placed {
            if clear_columns[slot] == 0u {
                for (var layer = 0u; layer < p.rows.z / 4u; layer++) {
                    textureStore(product, at, i32(layer), vec4(0.0));
                }
                clear_columns[slot] = 1u;
            }
            return;
        }
    }
    clear_columns[slot] = 0u;
    var sample_end = 0.0;
    var extinction = 0.0;
    for(var slice=0u;slice<p.rows.z;slice++) {
        if sparse && slice > 0u {
            let end = f32(slice) * dh / p.direction.y;
            while distance < end {
                if distance >= occupied_until {
                    let span = sun_path_span(start - p.direction.xyz * distance + left, apron);
                    occupied_until = distance + span.y;
                    if span.x > 0.25 {
                        distance += span.x;
                        if distance >= end { break; }
                    }
                    if span.x == span.y { continue; }
                }
                if !share_sample {
                    let width = min(min(end, occupied_until) - distance, sample_width);
                    if width <= 0.0 { break; }
                    tau += density(start - p.direction.xyz * (distance + 0.5 * width), footprint) * width;
                    distance += width;
                } else {
                    if distance >= sample_end {
                        let limit = min(distance + width_limit, f32(p.rows.z - 1u) * dh / p.direction.y);
                        let width = min(min(limit, occupied_until) - distance, sample_width);
                        if width <= 0.0 { break; }
                        sample_end = distance + width;
                        extinction = density(start - p.direction.xyz * (distance + 0.5 * width), footprint);
                    }
                    let next = min(end, sample_end);
                    tau += extinction * (next - distance);
                    distance = next;
                }
            }
            // Sparse traversal only indexes procedural weather. Integrate every
            // placed shape over the complete height slice, including skipped bins.
            if placed {
                let midpoint = start - p.direction.xyz * (end - 0.5 * dh / p.direction.y);
                tau += placed_sun_depth(midpoint, dh);
            }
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
                if placed {
                    tau += placed_sun_depth(vec3(xy.x + offset.x, height, xy.y + offset.y), sub);
                }
            }
        }
        packed[slice%4u]=min(65504.0,tau);
        if slice%4u==3u {textureStore(product,at,i32(slice/4u),packed);}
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
