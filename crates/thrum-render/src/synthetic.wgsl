@group(1) @binding(12) var<uniform> scene_exposure: vec4<f32>;
fn scene_storage_scale() -> f32 { return scene_exposure.x; }

// ABI2 opaque clustered forward diagnostic: Lambert + GGX/Smith/Schlick.
// Checked finite reverse-Z camera; prepared lighting selects indirect resources.
@group(0) @binding(0) var<uniform> view: ViewRecord;
@group(0) @binding(1) var<uniform> view_aux: ViewAuxRecord;
@group(1) @binding(0) var<uniform> light: DirectionalLight;
@group(1) @binding(18) var<uniform> environment_light: EnvironmentLight;
struct LocalSource {
    position_radius: vec4<f32>,
    // With how near its light goes on growing, squared.
    candela: vec4<f32>,
    // An axis scaled so that its product with the direction from the light, plus w, runs from zero
    // at the cone's edge to one inside it. All round is zero and one.
    cone: vec4<f32>,
    // Where a lamp in the player's own hand is drawn, with the like of `candela.w` for what is in the hand
    // too, or zero.
    hand: vec4<f32>,
}
@group(1) @binding(1) var<storage, read> local_lights: array<LocalSource>;
@group(1) @binding(2) var<storage, read> cluster_heads: array<ClusterHead>;
@group(1) @binding(3) var<storage, read> cluster_indices: array<u32>;
@group(0) @binding(2) var<uniform> shadows: ShadowCascades;
@group(0) @binding(3) var shadow_maps: texture_depth_2d_array;
@group(0) @binding(8) var shadow_filter_sampler: sampler;
struct MaterialRecord {
    base: vec4<f32>,
    emissive_cutoff: vec4<f32>,
    surface: vec4<f32>,
    flags: vec4<u32>,
    texture_layers: vec4<u32>,
    transmission: vec4<f32>,
}
@group(2) @binding(0) var<storage, read> materials: array<MaterialRecord>;
@group(2) @binding(1) var base_textures: texture_2d_array<f32>;
@group(2) @binding(2) var normal_textures: texture_2d_array<f32>;
@group(2) @binding(3) var orm_textures: texture_2d_array<f32>;
@group(2) @binding(4) var emissive_textures: texture_2d_array<f32>;
@group(2) @binding(5) var material_sampler: sampler;
@group(3) @binding(0) var<storage, read> instances: array<InstanceRecord>;
// Camera-visible physical slots, read only by `compacted_vertex`.
@group(0) @binding(5) var<storage, read> visible: array<u32>;
@group(3) @binding(1) var<storage, read> history: array<HistoryRecord>;
@group(3) @binding(2) var<uniform> serials: Serials;
// One mesh-arena vertex (`mesh_arena::MeshVertex`, 48 bytes): position and
// normal.x, normal.yz and uv, then tangent and bitangent sign.
@group(3) @binding(3) var<storage, read> mesh_vertices: array<MeshVertex>;
struct VertexOutput {
    // Invariant, so the depth prepass rasterizes the depth the forward pass writes.
    @builtin(position) @invariant position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) material: u32,
    @location(2) normal: vec3<f32>,
    @location(3) world_position: vec3<f32>,
    @location(4) clip_delta: vec4<f32>,
    @location(5) @interpolate(flat) history_valid: u32,
    @location(6) current_clip: vec4<f32>,
    // Contributed foliage's coverage interval [lo, hi) of the steady screen noise
    // (`plant_dissolve.wgsl`); read only when `scene_plant_dissolve` is set.
    @location(8) @interpolate(flat) plant_cover: vec2<f32>,
}
// Direct draws read the physical slot; compacted draws fetch it from the
// camera-visible list. History always uses the physical slot.
@vertex fn vertex(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) instance_index: u32) -> VertexOutput {
    return vertex_at(vertex_index, instance_index);
}
@vertex fn compacted_vertex(@builtin(vertex_index) vertex_index: u32, @builtin(instance_index) instance_index: u32) -> VertexOutput {
    return vertex_at(vertex_index, visible[instance_index]);
}
fn vertex_at(vertex_index: u32, slot: u32) -> VertexOutput {
    // The draw's index range and base vertex select the mesh in the arena.
    let vertex = mesh_vertices[vertex_index];
    let local = vertex.a.xyz;
    let n = vec3(vertex.a.w, vertex.b.xy);
    let instance = instances[slot];
    var output: VertexOutput;
    let model = presented_model(slot);
    let world = model * vec4(local,1.0);
    output.position = view.view_proj * world;
    output.position.z *= presented_nearer(slot);
    output.current_clip = view.unjittered_view_proj * world;
    if instance.ids.w == 0u { output.position = vec4(2.0, 2.0, 2.0, 1.0); }
    output.world_position = world.xyz;
    output.normal = presented_normal(slot, model) * n;
    output.uv = vertex.b.zw;
    output.material = instance.ids.y;
    let prior = history[slot];
    let valid = (serials.previous_lo != 0u || serials.previous_hi != 0u)
        && prior.identity.x == instance.ids.x
        && prior.identity.y == instance.ids.w
        && prior.identity.z == serials.previous_lo
        && prior.identity.w == serials.previous_hi;
    output.history_valid = select(0u, 1u, valid);
    // Form the difference before projection/interpolation. Identical submitted
    // camera and pose give exact zero without subtracting two rounded clips.
    let camera_delta = view.previous_view_proj - view.unjittered_view_proj;
    let world_delta = (prior.current - model) * vec4(local, 1.0);
    output.clip_delta = select(vec4(0.0),
        camera_delta * world + view.previous_view_proj * world_delta, valid);
    return output;
}
fn direct_brdf(base: vec3<f32>, metalness: f32, roughness: f32, n: vec3<f32>,
               l: vec3<f32>, v: vec3<f32>, irradiance: vec3<f32>, h: vec3<f32>, fresnel_power: f32) -> vec3<f32> {
    let ci = clamp(dot(n,l),0.0,1.0);
    let co = clamp(dot(n,v),0.0,1.0);
    if ci <= 0.0 || co <= 0.0 { return vec3(0.0); }
    let ch = clamp(dot(n,h),0.0,1.0);
    let alpha = ggx_alpha(roughness);
    let a2 = alpha*alpha;
    let d_base = (1.0-ch*ch)+ch*ch*a2;
    let d = a2/(3.14159265359*d_base*d_base);
    let f0 = mix(vec3(0.04),base,metalness);
    let fresnel = f0+(vec3(1.0)-f0)*fresnel_power;
    // Cancel Smith's ci*co and the outgoing cosine, then scale the remaining
    // ci/co pair. A grazing denominator cannot underflow into 0/0.
    let cosine_scale = max(ci,co);
    let ci_scaled = ci/cosine_scale;
    let co_scaled = co/cosine_scale;
    let smith_denominator = 2.0*(ci_scaled*sqrt(a2+(1.0-a2)*co*co)+co_scaled*sqrt(a2+(1.0-a2)*ci*ci));
    let specular_cosine = d*fresnel*ci_scaled/smith_denominator;
    let diffuse = (1.0-metalness)*(vec3(1.0)-fresnel)*base/3.14159265359;
    return (diffuse*ci+specular_cosine)*irradiance;
}
// A local light's irradiance on a surface that faces it, which falls to nothing at its reach and
// outside its beam.
fn local_irradiance(source: LocalSource, displacement: vec3<f32>, distance_squared: f32) -> vec3<f32> {
    let radius = source.position_radius.w;
    if distance_squared >= radius*radius { return vec3(0.0); }
    let distance = sqrt(distance_squared);
    var l = vec3(0.0,0.0,-1.0);
    if distance_squared > 0.000000000001 { l = displacement/distance; }
    let radial = distance/radius;
    let fade = max(0.0,1.0-radial*radial*radial*radial);
    let beam = clamp(source.cone.w-dot(source.cone.xyz,l),0.0,1.0);
    return source.candela.rgb*(beam*beam*fade*fade/max(distance_squared+source.candela.w,0.0001));
}
// The part of its light that reaches what holds a lamp from every side.
const HAND_FILL: f32 = 0.35;
fn local_radiance(base: vec3<f32>, metalness: f32, roughness: f32,
                  n: vec3<f32>, v: vec3<f32>, world_position: vec3<f32>, screen_position: vec4<f32>) -> vec3<f32> {
    if light.direction_to_light.w == 0.0 { return vec3(0.0); }
    var cluster = vec3<u32>(
        u32(clamp(floor((world_position.x+1.0)* (0.5 * f32(CLUSTER_X))),0.0,f32(CLUSTER_X - 1u))),
        u32(clamp(floor((world_position.y+1.0)* (0.5 * f32(CLUSTER_Y))),0.0,f32(CLUSTER_Y - 1u))),
        u32(clamp(floor(world_position.z*f32(CLUSTER_Z)),0.0,f32(CLUSTER_Z - 1u))));
    if view_aux.flags.x == 1u {
        let near = view_aux.near_far.x;
        let far = view_aux.near_far.y;
        let depth = near*far/(near+screen_position.z*(far-near));
        cluster = vec3<u32>(
            u32(clamp(floor(screen_position.x*view_aux.viewport_inv_viewport.z*f32(CLUSTER_X)),0.0,f32(CLUSTER_X - 1u))),
            u32(clamp(floor((1.0-screen_position.y*view_aux.viewport_inv_viewport.w)*f32(CLUSTER_Y)),0.0,f32(CLUSTER_Y - 1u))),
            u32(clamp(floor(log(depth/near)/log(far/near)*f32(CLUSTER_Z)),0.0,f32(CLUSTER_Z - 1u))));
    }
    let head = cluster_heads[(cluster.z*CLUSTER_Y+cluster.y)*CLUSTER_X+cluster.x];
    let in_hand = distance(world_position,view.camera_xyz_time.xyz) < view.hand;
    var sum = vec3(0.0);
    for (var i = 0u; i < head.count; i++) {
        let lamp = cluster_indices[head.offset+i];
        var source = local_lights[lamp];
        // The hand is drawn small and close to the eye, and lit by its own lamp as it is seen there.
        let own = in_hand && source.hand.w > 0.0;
        if own {
            source.position_radius = vec4(source.hand.xyz,source.position_radius.w);
            source.candela.w = source.hand.w;
        }
        let displacement = source.position_radius.xyz-world_position;
        let distance_squared = dot(displacement,displacement);
        let radius = source.position_radius.w;
        if distance_squared >= radius*radius { continue; }
        let distance = sqrt(distance_squared);
        var l = vec3(0.0,0.0,-1.0);
        if distance_squared > 0.000000000001 { l = displacement/distance; }
        let hv = l+v;
        var h = v;
        if dot(hv,hv)>0.000001 { h = normalize(hv); }
        let fresnel_power = pow(clamp(1.0-dot(v,h),0.0,1.0),5.0);
        let irradiance = local_irradiance(source,displacement,distance_squared);
        // Up close a softened lamp is a wide light, so its glint on something smooth is wide and faint.
        let wide = select(0.25*sqrt(source.candela.w)/max(distance,0.05),0.0,own);
        let roughness = select(roughness,sqrt(min(1.0,ggx_alpha(roughness)+wide)),wide > 0.0);
        sum += direct_brdf(base,metalness,roughness,n,l,v,irradiance,h,fresnel_power);
        // A hand and a lantern are so close round the flame that they light each other.
        if own {
            let round = 0.5+0.5*dot(n,l);
            sum += base*irradiance*(HAND_FILL*round*(1.0-0.7*metalness)/3.14159265359);
        }
    }
    return sum;
}
struct ShadowReceiver {
    position: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    normal: vec3<f32>,
}

// Fixed equal-area disk samples. No per-frame stochastic rotation.
const SHADOW_DISK = array<vec2<f32>,32>(
    vec2<f32>(0.125000000,0.000000000),
    vec2<f32>(-0.159645045,0.146247939),
    vec2<f32>(0.024436233,-0.278438271),
    vec2<f32>(0.201222239,0.262458779),
    vec2<f32>(-0.369267557,-0.065318231),
    vec2<f32>(0.349802466,-0.222515696),
    vec2<f32>(-0.117002079,0.435241902),
    vec2<f32>(-0.223135654,-0.429634123),
    vec2<f32>(0.484115115,0.176798064),
    vec2<f32>(-0.503641109,0.207895728),
    vec2<f32>(0.242788294,-0.518824483),
    vec2<f32>(0.179414374,0.572001296),
    vec2<f32>(-0.540757006,-0.313379738),
    vec2<f32>(0.634369523,-0.139464360),
    vec2<f32>(-0.387145845,0.550675126),
    vec2<f32>(-0.089439655,-0.690199644),
    vec2<f32>(0.549071757,0.462758258),
    vec2<f32>(-0.738878471,0.030554945),
    vec2<f32>(0.538955125,-0.536332334),
    vec2<f32>(-0.036058186,0.779791515),
    vec2<f32>(-0.512817532,-0.614526793),
    vec2<f32>(0.812359593,0.109301834),
    vec2<f32>(-0.688310641,0.478908616),
    vec2<f32>(0.188086057,-0.836061382),
    vec2<f32>(0.435033266,0.759191055),
    vec2<f32>(-0.850448410,-0.271316239),
    vec2<f32>(0.826102401,-0.381680263),
    vec2<f32>(-0.357888202,0.855155562),
    vec2<f32>(-0.319407334,-0.888033758),
    vec2<f32>(0.849908635,0.446688159),
    vec2<f32>(-0.944034646,0.248844503),
    vec2<f32>(0.536595808,-0.834529771)
);

// A continuous surface inside the filter footprint occludes only if it rises
// relative to the receiver plane faster than the Sun's elevation above it,
// tan(e)=1/g for receiver depth slope g. Accept 90% of that, capped.
const SURFACE_ELEVATION_FRACTION: f32 = 0.9;
const SURFACE_MAX_SLOPE: f32 = 0.25;
const SURFACE_MAX_GRADIENT: f32 = 30.0;

// A planar receiver predicts each neighboring texel's depth. Continuous terrain
// bends away from that plane; at grazing light a height deviation h appears as
// h/(n.l) along the ray. Accept bounded bending that grows with the tap's world
// offset, so a concave join near the receiver is not its own blocker.
fn surface_tolerance_per_uv(gradient: vec2<f32>, uv_metres_span: f32) -> f32 {
    let slope = min(length(gradient) * uv_metres_span, SURFACE_MAX_GRADIENT);
    let bend = min(SURFACE_ELEVATION_FRACTION / max(slope, 1e-3), SURFACE_MAX_SLOPE);
    return bend * (1.0 + slope * slope) / max(uv_metres_span, 1e-20);
}

const SUN_SEARCH_TEXELS: f32 = 8.0;
const SUN_MIN_FILTER_RADIUS: f32 = 1.25;
const NO_BLOCKER: f32 = 1e30;

struct CascadeReceiver {
    uv: vec2<f32>,
    depth: f32,
    gradient: vec2<f32>,
    bias: f32,
    epsilon: f32,
    metres_to_depth: f32,
    texel_metres: f32,
    tolerance_per_uv: f32,
    // How much higher than the receiver its own surface may go within a filter's footprint.
    highest: f32,
};

// A surface that bends explains casters that rise beside the receiver, never one that stands clear over the
// receiver itself. The four texels round it say which it is. The receiver's own surface, however steep, goes
// up to one side and down to the other, so not all four are above the receiver, or in a crease all are by a
// part of a texel's rise. The top of a roof is well above it in all four. Under one nothing is excused as
// bending, and the receiver's surface ends short of the roof: the plane of a wall goes on through a thin roof,
// and came out in the sunlight above it.
//
// The rises are measured from the receiver and not from its plane. Where the Sun grazes a wall its plane climbs
// by metres in a texel, past any roof, and then daylight stood along a joint in teeth, one to a texel.
const ROOFED_LEAST: vec2<f32> = vec2(0.2, 0.4);
const ROOFED_CREASE: f32 = 0.5;
const ROOFED_STEEPEST: f32 = 3.0;
const ROOFED_KEEPS: f32 = 0.1;
fn under_a_roof(index: u32, receiver: CascadeReceiver, size: f32) -> CascadeReceiver {
    let pixel = receiver.uv * size - 0.5;
    let first = floor(pixel);
    if any(first < vec2(0.0)) || any(first > vec2(size - 2.0)) { return receiver; }
    let depths = textureGather(shadow_maps, shadow_filter_sampler, (first + 1.0) / size, i32(index)).wzxy;
    let rises = depths - receiver.depth;
    let least = min(min(rises.x, rises.y), min(rises.z, rises.w));
    if least <= receiver.epsilon { return receiver; }
    let part = pixel - first;
    let above = mix(mix(rises.x, rises.y, part.x), mix(rises.z, rises.w, part.x), part.y);
    let texel = receiver.texel_metres * receiver.metres_to_depth;
    let crease = 0.25 * texel + ROOFED_CREASE * min(length(receiver.gradient) / size, ROOFED_STEEPEST * texel);
    let roofed = smoothstep(ROOFED_LEAST.x, ROOFED_LEAST.y, least / above) * smoothstep(1.0, 1.5, above / crease);
    var found = receiver;
    found.tolerance_per_uv *= 1.0 - roofed;
    if roofed > 0.0 { found.highest = ROOFED_KEEPS * above / roofed; }
    return found;
}

fn cascade_receiver(index: u32, receiver: ShadowReceiver, size: f32) -> CascadeReceiver {
    let matrix = shadows.light_view_proj[index];
    let p = (matrix * vec4(receiver.position, 1.0)).xyz;
    let uv = vec2(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    let dx = (matrix * vec4(receiver.dx, 0.0)).xyz;
    let dy = (matrix * vec4(receiver.dy, 0.0)).xyz;
    let plane = cross(dx, dy);
    var gradient = vec2(0.0);
    if abs(plane.z) > max(1e-20, max(abs(plane.x), abs(plane.y)) * 1e-6) {
        gradient = -plane.xy / plane.z * vec2(2.0, -2.0);
    }
    let metrics = shadows.cascade_metrics[index];
    let footprint = max(abs(gradient.x), abs(gradient.y)) * (0.25 / size);
    let normal_bias = 1.0 - clamp(dot(receiver.normal, light.direction_to_light.xyz), 0.0, 1.0);
    let bias = clamp(footprint, metrics.w, 8.0 * metrics.w) + 0.25 * metrics.w * normal_bias;
    let epsilon = max(0.06 * metrics.y * metrics.z, shadows.height_support.w);
    let tolerance = surface_tolerance_per_uv(gradient, 1.0 / (size * metrics.y * metrics.z));
    return under_a_roof(index,
        CascadeReceiver(uv, p.z, gradient, bias, epsilon, metrics.z, metrics.y, tolerance, 1e30), size);
}

fn receiver_gap(receiver: CascadeReceiver, texel: vec2<f32>, size: f32,
    phase: vec2<f32>, depth: f32) -> f32 {
    if depth <= 0.0 || depth <= receiver.depth + receiver.epsilon { return 0.0; }
    let uv = (texel + 0.5 + phase) / size;
    let delta = uv - receiver.uv;
    let gap = depth - receiver.depth - min(dot(receiver.gradient, delta), receiver.highest);
    let tolerance = receiver.epsilon + receiver.tolerance_per_uv * length(delta);
    if gap <= max(receiver.bias, tolerance) { return 0.0; }
    return gap / receiver.metres_to_depth;
}

fn caster_gap(index: u32, receiver: CascadeReceiver, texel: vec2<i32>, size: f32,
    phase: vec2<f32>) -> f32 {
    let depth = textureLoad(shadow_maps, texel, i32(index), 0);
    return receiver_gap(receiver, vec2<f32>(texel), size, phase, depth);
}

// Depth gather reads the four original texels of an interior filter cell.
// Use explicit clamping on the fringe so material sampler addressing never
// changes the shadow footprint. The mapped Sun uses only mip zero.
fn filter_cell(layer: u32, receiver: CascadeReceiver, first: vec2<f32>, size: f32,
    lower: f32, upper: f32, phase: vec2<f32>) -> vec4<f32> {
    let extent = vec2(size - 1.0);
    var top_left = first;
    var top_right = first + vec2(1.0, 0.0);
    var bottom_left = first + vec2(0.0, 1.0);
    var bottom_right = first + vec2(1.0);
    var depths: vec4<f32>;
    if all(first >= vec2(0.0)) && all(bottom_right <= extent) {
        // WGSL gather order is bottom-left, bottom-right, top-right, top-left.
        depths = textureGather(shadow_maps, shadow_filter_sampler, (first + 1.0) / size, i32(layer)).wzxy;
    } else {
        top_left = clamp(top_left, vec2(0.0), extent);
        top_right = clamp(top_right, vec2(0.0), extent);
        bottom_left = clamp(bottom_left, vec2(0.0), extent);
        bottom_right = clamp(bottom_right, vec2(0.0), extent);
        depths = vec4(
            textureLoad(shadow_maps, vec2<i32>(top_left), i32(layer), 0),
            textureLoad(shadow_maps, vec2<i32>(top_right), i32(layer), 0),
            textureLoad(shadow_maps, vec2<i32>(bottom_left), i32(layer), 0),
            textureLoad(shadow_maps, vec2<i32>(bottom_right), i32(layer), 0));
    }
    if all(depths <= vec4(max(0.0, receiver.depth + receiver.epsilon))) { return vec4(1.0); }
    let gaps = vec4(
        receiver_gap(receiver, top_left, size, phase, depths.x),
        receiver_gap(receiver, top_right, size, phase, depths.y),
        receiver_gap(receiver, bottom_left, size, phase, depths.z),
        receiver_gap(receiver, bottom_right, size, phase, depths.w));
    let lit = select(gaps > vec4(upper), vec4(true), gaps <= vec4(lower));
    return select(vec4(0.0), vec4(1.0), lit);
}

// For the minimum footprint each map texel is integrated once. Fractional
// footprint coverage keeps the ramp continuous across the snapped raster.
fn contact_filter(layer: u32, receiver: CascadeReceiver, size: f32, lower: f32, upper: f32,
    phase: vec2<f32>) -> f32 {
    let centre = receiver.uv * size - phase;
    let lo = centre - SUN_MIN_FILTER_RADIUS;
    let hi = centre + SUN_MIN_FILTER_RADIUS;
    let first = floor(lo);
    var lit = 0.0;
    for (var y = 0u; y < 4u; y += 2u) {
        let row = first + vec2(0.0, f32(y));
        let left = filter_cell(layer, receiver, row, size, lower, upper, phase);
        let right = filter_cell(layer, receiver, row + vec2(2.0, 0.0), size, lower, upper, phase);
        let weight_x = max(vec4(0.0),
            min(vec4(hi.x), first.x + vec4(1.0, 2.0, 3.0, 4.0)) -
            max(vec4(lo.x), first.x + vec4(0.0, 1.0, 2.0, 3.0)));
        let weight_y = max(vec2(0.0),
            min(vec2(hi.y), row.y + vec2(1.0, 2.0)) - max(vec2(lo.y), row.y + vec2(0.0, 1.0)));
        // Accumulate in the original raster order.
        let top = (weight_x * weight_y.x) * vec4(left.xy, right.xy);
        let bottom = (weight_x * weight_y.y) * vec4(left.zw, right.zw);
        lit += top.x;
        lit += top.y;
        lit += top.z;
        lit += top.w;
        lit += bottom.x;
        lit += bottom.y;
        lit += bottom.z;
        lit += bottom.w;
    }
    let width = 2.0 * SUN_MIN_FILTER_RADIUS;
    return lit / (width * width);
}

fn filter_outline(layer: u32, receiver: CascadeReceiver, size: f32, radius: f32,
    lower: f32, upper: f32, phase: vec2<f32>) -> f32 {
    if radius <= SUN_MIN_FILTER_RADIUS {
        return contact_filter(layer, receiver, size, lower, upper, phase);
    }
    var visible = 0.0;
    // Nine bilinear taps spread the minimum footprint over neighbouring texels.
    for (var tap = 0u; tap < 9u; tap++) {
        let offset = select(SHADOW_DISK[(tap * 4u + 1u) % 32u], vec2(0.0), tap == 0u);
        let pixel = receiver.uv * size + offset * radius - phase - 0.5;
        let first = floor(pixel);
        let blend = fract(pixel);
        let lit = filter_cell(layer, receiver, first, size, lower, upper, phase);
        let inverse = 1.0 - blend;
        let weights = vec4(inverse.x * inverse.y, blend.x * inverse.y,
                           inverse.x * blend.y, blend.x * blend.y);
        let coverage = weights * lit;
        visible += coverage.x;
        visible += coverage.y;
        visible += coverage.z;
        visible += coverage.w;
    }
    return visible / 9.0;
}

// The first layer owns the projection and blocker search. Integrate each
// shifted outline in that same coordinate system before averaging coverage.
fn filtered_shadow(index: u32, receiver: CascadeReceiver, size: f32, radius: f32,
    lower: f32, upper: f32) -> f32 {
    if sun_shares && radius <= SUN_MIN_FILTER_RADIUS {
        // No ray met a blocker. The footprint is small then, and where the four pixels each find a quarter
        // of it lit, all of it is.
        let corner = floor(receiver.uv * size - SUN_MIN_FILTER_RADIUS) + 2.0 * quad_place;
        if !quad_any(any(filter_cell(index, receiver, corner, size, lower, upper, vec2(0.0)) < vec4(1.0))) {
            return 1.0;
        }
    }
    if shadows.cascade_metrics[index].x > SUN_OUTLINE_RADIUS {
        return filter_outline(index, receiver, size, radius, lower, upper, vec2(0.0));
    }
    let first = u32(shadows.profile.w) + 3u * index;
    // The pixels of a quad each begin with another outline. Where all four stand in the light, or in the
    // dark, so does everything near them, and the other outlines have nothing to add.
    let own = select(0u, quad_number(), sun_shares);
    var visible = 0.0;
    for (var turn = 0u; turn < 4u; turn++) {
        let outline = (own + turn) & 3u;
        visible += filter_outline(select(first + outline - 1u, index, outline == 0u), receiver, size, radius,
            lower, upper, select(SUN_OUTLINE_PHASES[max(outline, 1u) - 1u], vec2(0.0), outline == 0u));
        if sun_shares && turn == 0u {
            let says = quad_sum(vec4(select(0.0, 1.0, visible > 0.0), select(0.0, 1.0, visible < 0.9999), 0.0, 0.0));
            if says.x < 0.5 { return 0.0; }
            if says.y < 0.5 { return 1.0; }
        }
    }
    return visible * 0.25;
}

// Whether the footprint of a quad whose rays were all blocked holds no light: each of its pixels reads
// eight texels, spread over it. That is what the filter would find in the middle of a shadow.
fn all_dark(index: u32, receiver: CascadeReceiver, size: f32, radius: f32, upper: f32) -> bool {
    let turn = quad_number();
    let first = floor(receiver.uv * size + SHADOW_DISK[(8u * turn + 3u) % 32u] * radius - 0.5);
    let second = floor(receiver.uv * size + SHADOW_DISK[(8u * turn + 7u) % 32u] * radius - 0.5);
    let lit = filter_cell(index, receiver, first, size, 0.0, upper, vec2(0.0))
        + filter_cell(index, receiver, second, size, 0.0, upper, vec2(0.0));
    return !quad_any(any(lit > vec4(0.0)));
}

struct BlockerSearch {
    nearest: f32,
    centre_gap: f32,
    covered: bool,
};

// Whether the four pixels of a quad search the Sun's maps together. Only while all four go the same way:
// `sun_met` begins it, and whatever goes on for a single pixel ends it.
var<private> sun_shares: bool = false;

// The scalar and gather filters share one search. The fine map can
// join the two adjacent depth ranges only if all nine rays are blocked.
// The pixels of a quad each send the middle ray and two of the eight round it.
fn nearest_blocker(index: u32, receiver: CascadeReceiver, size: f32, radius: f32, lower: f32,
    upper: f32) -> BlockerSearch {
    var nearest = NO_BLOCKER;
    var centre_gap = 0.0;
    var covered = true;
    let rays = select(9u, 3u, sun_shares);
    for (var ray = 0u; ray < rays; ray++) {
        let tap = select(ray, 4u * ray - 3u + quad_number(), sun_shares && ray > 0u);
        let offset = select(SHADOW_DISK[(tap * 4u + 1u) % 32u], vec2(0.0), tap == 0u);
        let pixel = receiver.uv * size + offset * radius;
        if any(pixel < vec2(0.0)) || any(pixel >= vec2(size)) {
            covered = false;
            continue;
        }
        let gap = caster_gap(index, receiver, vec2<i32>(pixel), size, vec2(0.0));
        if tap == 0u { centre_gap = gap; }
        covered = covered && gap > 0.0 && gap <= 2.0 * upper;
        if gap > lower && gap <= upper { nearest = min(nearest, gap); }
    }
    if sun_shares {
        nearest = nearest_in_quad(nearest);
        covered = !quad_any(!covered);
    }
    return BlockerSearch(nearest, centre_gap, covered);
}

// The nearest of what the four pixels found, or `NO_BLOCKER` for all.
fn nearest_in_quad(gap: f32) -> f32 {
    // As the slope of a distance of 1e30 is nothing but that, compare how close they are.
    var close = select(1.0 / max(gap, 1e-6), 0.0, gap >= NO_BLOCKER);
    close = max(close, close + (1.0 - 2.0 * quad_place.x) * dpdxFine(close));
    close = max(close, close + (1.0 - 2.0 * quad_place.y) * dpdyFine(close));
    return select(1.0 / max(close, 1e-20), NO_BLOCKER, close <= 0.0);
}

fn penumbra_layer(first: u32, world_radius: f32) -> u32 {
    let last = u32(shadows.profile.x) - 1u;
    var layer = first;
    for (; layer < last; layer++) {
        if shadows.cascade_metrics[layer].y * SUN_SEARCH_TEXELS >= world_radius { break; }
    }
    if sun_shares { layer = u32(quad_first(vec3(f32(layer))).x); }
    return layer;
}

// The adjacent map has twice the texel pitch. Inside a solid shadow,
// include the near side only where that map can resolve its penumbra.
// Smaller contact shadows stay local, even in a wider footprint.
fn far_filter_start(split: f32, nearest: f32, fine: BlockerSearch) -> f32 {
    let adjacent = fine.covered && nearest < 2.0 * split;
    let resolved = split * (2.0 * SUN_MIN_FILTER_RADIUS / SUN_SEARCH_TEXELS);
    return select(split, resolved, adjacent);
}

fn cascade_visibility(index: u32, receiver: ShadowReceiver) -> f32 {
    let size = f32(textureDimensions(shadow_maps).x);
    let local = cascade_receiver(index, receiver, size);
    let outside = any(local.uv < vec2(0.0)) || any(local.uv > vec2(1.0)) || local.depth < 0.0 || local.depth > 1.0;
    if sun_shares { sun_shares = !quad_any(outside); }
    if outside { return 1.0; }
    // A map holds a caster above its range at the range's end, so ask how far the casters
    // really go. The search layer that follows from it is coarse enough to measure that gap.
    let maximum_gap = max(0.0, shadows.height_support.z
        - dot(receiver.position, light.direction_to_light.xyz));
    var gap_bound = maximum_gap;
    if shadows.height_support.y > 1e-6 {
        gap_bound = min(maximum_gap, max(0.0, shadows.height_support.x - receiver.position.y)
            / shadows.height_support.y);
    }
    let search_layer = penumbra_layer(index, gap_bound * SUN_TAN_RADIUS);
    let local_radius = min(SUN_SEARCH_TEXELS, gap_bound * SUN_TAN_RADIUS / local.texel_metres);
    let split = select(NO_BLOCKER, SUN_SEARCH_TEXELS * local.texel_metres / SUN_TAN_RADIUS,
        search_layer != index);
    let near = nearest_blocker(index, local, size, local_radius, 0.0, split);
    let near_radius = clamp(near.nearest * SUN_TAN_RADIUS / local.texel_metres, SUN_MIN_FILTER_RADIUS,
        SUN_SEARCH_TEXELS);
    // A solid wall can straddle the split. Share adjacent comparisons
    // only inside the shadow, where the entire fine search is blocked.
    // At an open edge the broad filter would spread contact onto bare ground.
    let covered = near.covered && near.nearest < NO_BLOCKER;
    let near_end = select(split, 2.0 * split, covered);
    if sun_shares && covered && all_dark(index, local, size, near_radius, near_end) { return 0.0; }
    let near_filtered = filtered_shadow(index, local, size,
        select(near_radius, SUN_MIN_FILTER_RADIUS, near.nearest == NO_BLOCKER), 0.0, near_end);
    var dark = near_filtered <= 0.0;
    if sun_shares { dark = !quad_any(!dark); }
    if dark || search_layer == index { return near_filtered; }
    let remote = cascade_receiver(search_layer, receiver, size);
    let far = nearest_blocker(search_layer, remote, size,
        min(SUN_SEARCH_TEXELS, gap_bound * SUN_TAN_RADIUS / remote.texel_metres), split, NO_BLOCKER);
    var nearest = min(far.nearest, select(NO_BLOCKER, near.centre_gap, near.centre_gap > split));
    if sun_shares { nearest = nearest_in_quad(nearest); }
    if nearest == NO_BLOCKER { return near_filtered; }
    let world_radius = nearest * SUN_TAN_RADIUS;
    let filter_layer = penumbra_layer(index, world_radius);
    let filtered = cascade_receiver(filter_layer, receiver, size);
    let radius = clamp(world_radius / filtered.texel_metres, SUN_MIN_FILTER_RADIUS, SUN_SEARCH_TEXELS);
    let far_filtered = filtered_shadow(filter_layer, filtered, size, radius,
        far_filter_start(split, nearest, near), NO_BLOCKER);
    sun_shares = false;
    if far.nearest == NO_BLOCKER && near.centre_gap > split && far_filtered >= 1.0 {
        // A small caster omitted from the broader search keeps its soft core
        // where the fine map saw it in the receiver's own texel.
        return min(near_filtered, filtered_shadow(index, local, size, SUN_MIN_FILTER_RADIUS, split, NO_BLOCKER));
    }
    return min(near_filtered, far_filtered);
}

const HORIZON_STEPS: u32 = 96u;

// Fraction of the solar disk above a straight horizon whose elevation is
// offset from the disk centre by t solar radii (t>0: centre above horizon).
fn disk_above(t: f32) -> f32 {
    let c = clamp(t,-1.0,1.0);
    return 0.5+(c*sqrt(max(0.0,1.0-c*c))+asin(c))/3.14159265;
}

// Terrain-scale Sun visibility beyond the cascades: march the highest caster
// surface toward the Sun's azimuth and compare the steepest horizon with the
// solar disk. Steps grow geometrically from two texels to the map edge.
fn horizon_visibility(receiver: ShadowReceiver) -> f32 {
    let horizon = shadows.horizon;
    let l = light.direction_to_light.xyz;
    let flat = length(l.xz);
    if horizon.x <= 0.0 || flat < 1e-4 { return 1.0; }
    let azimuth = l.xz/flat;
    let sun_elevation = atan2(l.y,flat);
    let solar_radius = atan(SUN_TAN_RADIUS);
    // Horizons below the lower limb leave the disk whole; above the upper limb
    // they hide it. Both bounds end the march early without changing the result.
    let lower_limb = tan(sun_elevation-solar_radius);
    let upper_limb = tan(min(sun_elevation+solar_radius,1.5));
    let rise = shadows.height_support.x-receiver.position.y;
    let texel = horizon.w;
    let start = 2.0*texel;
    if lower_limb >= 0.0 && rise <= lower_limb*start { return 1.0; }
    let reach = 1.0/max(horizon.z,1e-20);
    let ratio = pow(reach/start,1.0/f32(HORIZON_STEPS-1u));
    // Nearest-texel heights can stand half a texel's rise above the true
    // surface on a slope; allow that much before a sample counts as horizon.
    let extent = vec2<f32>(f32(SHADOW_HEIGHT_SIZE));
    var steepest = -1e9;
    var distance = start;
    for (var i = 0u; i < HORIZON_STEPS; i++) {
        // A nonnegative slope threshold rises with distance. A negative one falls,
        // so even lower terrain can still rise above it farther along the ray.
        let threshold = max(lower_limb,steepest);
        if steepest >= upper_limb || (threshold >= 0.0 && rise <= threshold*distance) { break; }
        let q = receiver.position.xz+azimuth*distance;
        let clip = shadows.height_view_proj*vec4(q.x,0.0,q.y,1.0);
        let uv = vec2(clip.x*0.5+0.5,0.5-clip.y*0.5);
        if any(uv<vec2(0.0)) || any(uv>vec2(1.0)) { break; }
        let texel_index = clamp(vec2<i32>(uv*extent),vec2(0),vec2<i32>(extent)-1);
        let depth = textureLoad(shadow_maps,texel_index,i32(SHADOW_HEIGHT_LAYER),0);
        if depth > 0.0 {
            let height = (depth-horizon.y)/horizon.x;
            steepest = max(steepest,(height-receiver.position.y-0.5*texel*0.25)/distance);
        }
        distance *= ratio;
    }
    if steepest <= -1e8 { return 1.0; }
    return disk_above((sun_elevation-atan(steepest))/solar_radius);
}

fn mapped_sun_visibility(eye: vec3<f32>, receiver: ShadowReceiver) -> f32 {
    let shares = sun_shares;
    var away = distance(receiver.position, eye);
    if shares { away = quad_first(round(quad_sum(vec4(away)).xyz * 256.0)).x / 1024.0; }
    let choice = sun_cascade_choice(shadows.profile, shadows.cascade_metrics[0].x, away);
    if choice.fade >= 1.0 { return horizon_visibility(receiver); }
    var visibility = cascade_visibility(choice.layer, receiver);
    if choice.blend > 0.0 {
        sun_shares = shares;
        visibility = mix(visibility, cascade_visibility(choice.layer + 1u, receiver), choice.blend);
    }
    if choice.fade > 0.0 {
        let horizon = horizon_visibility(receiver);
        visibility = select(visibility, min(visibility, horizon), light.direction_to_light.y < LOW_SUN_SINE);
        return mix(visibility, horizon, choice.fade);
    }
    return low_sun_terrain(visibility, receiver);
}

fn sun_visibility(_input: VertexOutput, receiver: ShadowReceiver) -> f32 {
    return mapped_sun_visibility(view.camera_xyz_time.xyz, receiver);
}
// Whether the search works out slopes of its own, so that every pixel of a quad has to enter it.
const SUN_SEARCH_HAS_SLOPES: bool = false;

// Within a few degrees of the horizon, rays that clip a distant crest cross a
// wedge of terrain whose faces are nearly edge-on to the light; a depth map
// cannot hold that wedge. The height-map horizon can, so it bounds terrain
// occlusion there. It only darkens.
const LOW_SUN_SINE: f32 = 0.1;
fn low_sun_terrain(visibility: f32, receiver: ShadowReceiver) -> f32 {
    if visibility <= 0.0 || light.direction_to_light.y >= LOW_SUN_SINE { return visibility; }
    return min(visibility,horizon_visibility(receiver));
}

// Whether the Sun lights a surface turned this way, so that its shadow is worth the search. The search is
// the dearest thing a surface does, and one that faces away gets nothing whatever it would find.
//
// The slopes never decide this. Reading them first makes every pixel of a quad work them out: Metal's
// compiler moves slopes that only the search reads into the search, where a neighbour that faces away
// takes no part, and the pixels at the edge of a shape are then shaded at random.
fn faces_sun(n: vec3<f32>, receiver: ShadowReceiver) -> bool {
    let slopes = dot(receiver.dx, receiver.dx) + dot(receiver.dy, receiver.dy);
    return SUN_SEARCH_HAS_SLOPES || (slopes < 1e30 && dot(n, light.direction_to_light.xyz) > 0.0
        && sun_counts(receiver.position));
}

// Sunlight, at the picture's exposure, that not even a mirror shows. By night there is none at all, and
// yet a Sun below the horizon would ask for the longest searches.
const SUN_UNSEEN: f32 = 1e-7;
fn sun_counts(position: vec3<f32>) -> bool {
    return any(sun_irradiance(position) * scene_storage_scale() > vec3(SUN_UNSEEN));
}

// Whether the Sun's shadow is worth the search for any pixel of this one's quad. All four then search
// together, if they lie close together.
fn sun_met(wanted: bool, receiver: ShadowReceiver, pixel: vec4<f32>) -> bool {
    quad_enter(pixel);
    let from_eye = receiver.position - view.camera_xyz_time.xyz;
    sun_shares = !SUN_SEARCH_HAS_SLOPES && quad_is_close(from_eye, 0.25 * quad_sum(vec4(from_eye, 0.0)).xyz);
    return quad_any(wanted);
}

fn ambient_source(n: vec3<f32>) -> vec3<f32> {
    if environment_light.horizontal_irradiance.w==0.0 { return light.ambient_irradiance.rgb; }
    // Signed SH coefficients are retained. Only the final reconstructed
    // irradiance is repaired; approximation risk is recorded by normal probes.
    return max(evaluate_sky_diffuse(environment_light.sky_diffuse,n),vec3(0.0));
}

fn ambient_irradiance(n: vec3<f32>, world_position: vec3<f32>, pixel_position: vec4<f32>) -> vec3<f32> {
    return ambient_source(n);
}

// Fixed per-pipeline for contributed foliage. Ordinary scene materials retain
// their authored normal and do not reject coverage.
override scene_two_sided_material: bool = false;
override scene_alpha_cutoff: f32 = 0.0;
// Contributed foliage's tier dissolve: discard outside the fragment's coverage interval
// before any material read, so a crossover shades each pixel with exactly one tier.
override scene_plant_dissolve: bool = false;

fn read_surface_material(input: VertexOutput) -> MaterialRecord {
    return materials[input.material];
}

fn shade(input: VertexOutput, receiver: ShadowReceiver, front_facing: bool, shadowed: bool) -> vec4<f32> {
    if scene_plant_dissolve && plant_dissolved(input.position.xy, input.plant_cover) { discard; }
    return shade_material(input, receiver, front_facing, shadowed,
        read_surface_material(input), normalize(input.normal));
}

fn shade_material(input: VertexOutput, receiver: ShadowReceiver, front_facing: bool, shadowed: bool,
                  material: MaterialRecord, shading_normal: vec3<f32>) -> vec4<f32> {
    let base=textureSampleBias(base_textures,material_sampler,input.uv,i32(material.texture_layers.x),view.mip_bias);
    if scene_alpha_cutoff > 0.0 && base.a < scene_alpha_cutoff { discard; }
    let orm=textureSampleBias(orm_textures,material_sampler,input.uv,i32(material.texture_layers.z),view.mip_bias);
    let emissive=textureSampleBias(emissive_textures,material_sampler,input.uv,i32(material.texture_layers.w),view.mip_bias);
    return shade_texels(input, receiver, front_facing, shadowed, material, shading_normal, base, orm, emissive);
}

// How much more of the Sun a surface throws back the more the Sun grazes it. What is no surface but
// a mass of leaves, as ground is where a meadow stands on it, says less than 1.
var<private> surface_sheen: f32 = 1.0;

// Light a surface whose pictures were read already, here or by a contribution with its own.
fn shade_texels(input: VertexOutput, receiver: ShadowReceiver, front_facing: bool, shadowed: bool,
                material: MaterialRecord, shading_normal: vec3<f32>,
                base: vec4<f32>, orm: vec4<f32>, emissive: vec4<f32>) -> vec4<f32> {
    // Keep implicit-derivative texture operations before the divergent Sun searches.
