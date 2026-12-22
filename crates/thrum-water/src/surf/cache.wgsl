const CACHE_MESH_NODE = 0u;
const CACHE_LATTICE_NODE = 1u;
const CACHE_REST = 2u;
const CACHE_CONTOUR = 3u;
const CACHE_NEIGHBOUR = 4u;
const CACHE_RING_EDGE = 5u;
const CACHE_PREVIOUS_STAGE = 6u;
const CACHE_LATTICE = 7u;

struct CacheSettings {
    anchor: vec2<f32>,
    count: u32,
    components: u32,
    heights: vec4<f32>,
    chop_dt: vec2<f32>,
    shore_size: vec2<u32>,
    camera_planes: array<vec4<f32>, 4>,
    vertical_bounds: vec4<f32>,
    component_ends: vec4<u32>,
    shore_features: vec2<u32>,
    plunge_centre: vec2<f32>,
    inlet: array<vec4<f32>,4>,
}
struct CacheSample {
    current: vec4<f32>,
    previous: vec4<f32>,
    film: vec2<u32>,
    unresolved_throw: vec2<u32>,
}
@group(0) @binding(0) var<uniform> cache_settings: CacheSettings;
@group(0) @binding(1) var<storage, read> mesh: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> components: array<Component>;
@group(0) @binding(3) var<storage, read_write> cache: array<CacheSample>;

fn inlet_modes()->array<vec4<f32>,4> { return cache_settings.inlet; }
fn surf_component(i: u32) -> Component { return components[i]; }

fn cache_column(point: vec2<f32>, body: u32, row: MapRow, previous: bool) -> SurfColumn {
    let record = map.bodies[body];
    let stage = select(record.level.y, record.level.z - record.level.x, previous);
    return surf_column_at(point, body, row, stage, cache_settings.heights, cache_settings.components, previous);
}

fn cache_row(point: vec2<f32>, body: u32, previous: bool) -> MapRow {
    let record = map.bodies[body];
    let stage = select(record.level.y, record.level.z - record.level.x, previous);
    var row = MapRow(vec3(record.level.x + stage, 0.0, 0.0), record.gains);
    if record.layers.x == 2u {
        let cell = map_cell(point);
        var rows: array<MapRow, BODY_LIMIT>;
        for (var i = 0u; i <= body; i++) {
            rows[i] = map_body(point, cell, surf_body_at(i, previous), &rows);
        }
        row = rows[body];
        if cell.inside && !chart_contains(cell, record) {
            row = continued_chart(cell, record, row);
        }
    }
    return row;
}

struct CachePair {
    now: SurfPoint,
    before: SurfPoint,
    roof: vec4<f32>,
    horizon: vec2<f32>,
    drift:f32,
}

// Decode the compact distance and left/right horizon before filtering.
// Length of the blended normal measures support at a departing edge.
struct Aperture {
    plane: vec4<f32>,
    horizon: vec2<f32>,
    drift:f32,
}
fn plane_normal(p:vec2<f32>)->vec3<f32>{
    if p.x>1.5 {return vec3(0.0);}
    let z=1.0-abs(p.x)-abs(p.y);
    let xy=p+select(vec2(1.0),vec2(-1.0),p>=vec2(0.0))*max(-z,0.0);
    return normalize(vec3(xy,z));
}

fn exit_plane(point:vec2<f32>,phase:f32) -> Aperture {
    let s = dot(point-surf.transect.xy,surf.transect.zw);
    if s < 0.0 || s >= surf.reach.z*surf.reach.w {return Aperture(vec4(0.0),vec2(0.0),0.0);}
    let uv=vec2(s/surf.reach.z,(phase-1.0)*surf.coarse.w);
    let at = vec2<i32>(floor(uv)) + vec2(0,i32(surf.jet.w+surf.coarse.w)+1);
    let f = fract(uv);
    let a=textureLoad(breaker_section,at,0);
    let b=textureLoad(breaker_section,at+vec2(1,0),0);
    let c=textureLoad(breaker_section,at+vec2(0,1),0);
    let d=textureLoad(breaker_section,at+vec2(1,1),0);
    let values=mat4x4(unpack4x8unorm(u32(a.w)),unpack4x8unorm(u32(b.w)),
        unpack4x8unorm(u32(c.w)),unpack4x8unorm(u32(d.w)));
    let wx=vec2(1.0-f.x,f.x);
    let w=vec4(wx*(1.0-f.y),wx*f.y);
    let data=values*w;
    let normal=mat4x3(plane_normal(a.xy),plane_normal(b.xy),plane_normal(c.xy),plane_normal(d.xy))*w;
    return Aperture(vec4(normal,data.x),data.yz,dot(vec4(a.z,b.z,c.z,d.z),w));
}

fn cache_evaluate(column: SurfColumn, point: vec2<f32>, row: MapRow,
    dt: f32, current: bool, both: bool, footprint: u32) -> CachePair {
    if !column.valid { return CachePair(column.empty, column.empty, vec4(0.0),vec2(0.0),0.0); }
    // A separated previous stage still uses the same sum, at its own time.
    let ordinary = cache_moments(column, point, row, dt, current, both, true, footprint);
    var swash: CacheMoments;
    if column.inner > 0.0 {
        swash = cache_moments(column, point, row, dt, current, both, false, select(footprint, CACHE_CONTOUR, footprint == CACHE_REST));
    }
    let chop = cache_settings.chop_dt.x;
    var result: CachePair;
    result.now = surf_column_result(column, point, row, chop, ordinary.now, swash.now, select(-dt,0.,current));
    // Only the overturning sheet carries the jet label and roof.
    // The shallow flow is Eulerian. Extending the label to that grid
    // left a jump in the short-wave footprint at the last wet panel.
    result.drift=result.now.runup.z;
    let sheet=result.now.transport.z*(1.-result.now.runup.x);
    if current && result.now.incident_phase >= 1.0 && sheet > 0.0 && footprint != CACHE_LATTICE {
        let opening = exit_plane(point,result.now.incident_phase);
        result.roof = opening.plane * sheet;
        result.horizon = opening.horizon * sheet;
        result.drift += opening.drift * sheet;
    }
    if both {
        result.before = surf_column_result(column, point, row, chop, ordinary.before, swash.before, -dt);
    }
    return result;
}

fn cache_sample(point: vec2<f32>, body: u32, previous: bool, footprint: u32) -> CachePair {
    let record = map.bodies[body];
    let dt = cache_settings.chop_dt.y;
    var same_stage = record.level.x + record.level.y == record.level.z;
    if previous && record.layers.x == 2u {
        // A receiving body can change stage while the chart itself stays put.
        for (var id = 0u; id < body; id++) {
            let receiver = map.bodies[id];
            same_stage = same_stage && receiver.level.x + receiver.level.y == receiver.level.z;
        }
    }
    let row = cache_row(point, body, false);
    let column = cache_column(point, body, row, false);
    var pair = cache_evaluate(column, point, row, dt, true, previous && same_stage, footprint);
    if previous && !same_stage {
        let old_row = cache_row(point, body, true);
        let old_column = cache_column(point, body, old_row, true);
        pair.before = cache_evaluate(old_column, point, old_row, dt, false, false, CACHE_PREVIOUS_STAGE).now;
    }
    return pair;
}

fn rendered_breaking_face(sample: SurfPoint) -> f32 {
    if surf.coarse.w > 0.0 { return plunging_lip(sample); }
    let phase = sample.phase;
    let wraps_lip = smoothstep(-0.86, -0.42, phase);
    let falling_face = 1.0 - smoothstep(0.51, 1.31, phase);
    return breaking_strength(sample) * wraps_lip * falling_face;
}

fn unresolved_throw(sample: SurfPoint, spacing: f32) -> vec2<f32> {
    // When one cell spans much of the pitching phase, its triangle can
    // bridge the fold as a blade. Retain the steep height profile and its
    // whitewater while fading the horizontal throw that the mesh cannot resolve.
    return sample.section_throw * smoothstep(0.25, 0.65, spacing * sample.phase_step);
}

fn visible_shore_face(point: vec2<f32>, halo: vec2<f32>) -> bool {
    let bounds = cache_settings.vertical_bounds;
    if bounds.z == 0.0 { return true; }
    // A visible fragment can read the envelope past its crest projection
    // and tangential footprint.
    let lo = vec3(point.x - halo.x, bounds.x, point.y - halo.y);
    let hi = vec3(point.x + halo.x, bounds.y, point.y + halo.y);
    for (var i = 0u; i < 4u; i++) {
        let plane = cache_settings.camera_planes[i];
        let extreme = max(lo * plane.xyz, hi * plane.xyz);
        let scale = dot(max(abs(lo), abs(hi)), abs(plane.xyz)) + abs(plane.w) + 1.0;
        let guard=select(0.000002*scale,0.01+0.000008*scale,bounds.z==2.0);
        if dot(extreme, vec3(1.0)) + plane.w < -guard { return false; }
    }
    return true;
}

fn cache_shore_face(i: u32) {
    let size = cache_settings.shore_size;
    let count = size.x * size.y;
    let node = i - cache_settings.count;
    if node > count || count == 0u { return; }
    var result: CacheSample;
    if node == count {
        result.unresolved_throw = size;
    } else {
        let uv = vec2<f32>(vec2(node % size.x, node / size.x)) / vec2<f32>(size - 1u);
        let span = vec2<f32>(map.size_count_sea.xy - 1u) * map.origin_spacing_margin.z;
        let point = map.origin_spacing_margin.xy + uv * span;
        let distance = abs(point - cache_settings.anchor);
        // Four cells to reach the crest, seven along it, one for bilinear interpolation.
        let halo = 12.0 * span / vec2<f32>(size - 1u);
        let foam = (cache_settings.shore_features.x & 1u) != 0u &&
            max(distance.x, distance.y) > max(0.0, 80.0 - max(halo.x, halo.y));
        let show_index = (cache_settings.shore_features.x & 2u) != 0u;
        // The overlay samples rest positions, the distant film samples
        // displaced points. Keep both supports when both are requested.
        let margin=select(0.0,cache_settings.vertical_bounds.w,show_index);
        if (foam || show_index) && visible_shore_face(point, halo+vec2(margin)) {
            let answer = map_sample(point);
            if answer.body != NO_BODY && answer.has_bed {
                cache_observe(CACHE_LATTICE_NODE, 1u);
                let sample = cache_sample(point, answer.body, false, CACHE_LATTICE).now;
                let strength = breaking_strength(sample);
                if foam && strength > 0.0 {
                    let displaced_bed = map_cell(point + sample.displacement.xz);
                    if displaced_bed.inside && answer.row.water.x + sample.displacement.y > displaced_bed.bed {
                        result.current = strength * vec4(cos(sample.phase), sin(sample.phase), 1.0, 0.0);
                        // This is a shore-lattice sample. The mesh's history lanes
                        // carry the strength-weighted phase gradient in radians per metre.
                        result.previous = vec4(strength * sample.phase_step * sample.direction, 0.0, 0.0);
                    }
                }
                if show_index {
                    result.current.w = sample.index;
                }
            }
        }
    }
    cache[i] = result;
}

@compute @workgroup_size(64)
fn fill_surf_cache(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= cache_settings.count {
        cache_shore_face(i);
        return;
    }
    let vertex = mesh[i];
    let sea = vertex.w == 0.0;
    let body = select(u32(vertex.w) - 1u, map.size_count_sea.w, sea);
    let anchor = select(vec2(0.0), floor(cache_settings.anchor), sea);
    let point = anchor + vertex.xy;
    var result: CacheSample;
    let local = vertex.xy / vertex.z;
    let spacing = select(0.0, vertex.z, sea);
    let reduced=cache_settings.shore_features.y!=0u;
    let plunging = !SURF_RUNUP_ENABLED && surf.jet.x>0.;
    let inner = sea_inner_radius(vertex.z,reduced,plunging);
    let outer = ring_edge(vertex.z,reduced);
    // Only the hole of the quarter-metre ring moves. The two
    // finer rings follow it, including their outer boundaries.
    var radius = max(abs(local.x),abs(local.y));
    var hole_radius = radius;
    if sea && vertex.z <= 0.25 {
        let shifted = abs((vertex.xy - cache_settings.plunge_centre) / vertex.z);
        hole_radius = max(shifted.x, shifted.y);
        if vertex.z < 0.25 {radius = hole_radius;}
    }
    if sea && (hole_radius < inner - 1.0 || radius > outer) {
        cache[i] = result;
        return;
    }
    // A drawn vertex is within one grid step of this normal tap. Every
    // vertex of its triangles is within one more. Test their enclosing box
    // with the sheet's complete displacement bound before touching the bed.
    // On the reduced offshore rings patches connect their centre to
    // perimeter vertices two grid steps away, plus one tap for normals.
    let steps=select(2.0,3.0,sea && reduced && vertex.z>=8.0);
    let halo = steps * vertex.z + cache_settings.vertical_bounds.w;
    if visible_shore_face(point, vec2(halo)) && map_cell(point).inside {
        cache_observe(CACHE_MESH_NODE, 1u);
        var pair: CachePair;
        var face: f32;
        var throw_now: vec2<f32>;
        var throw_before: vec2<f32>;
        if sea && radius >= outer {
            let coarse = local * 0.5;
            let coarse_spacing = 2.0 * vertex.z;
            let a = anchor + floor(coarse) * coarse_spacing;
            let fraction = fract(coarse);
            let blend = max(fraction.x, fraction.y);
            pair = cache_sample(a, body, true, CACHE_RING_EDGE);
            face = rendered_breaking_face(pair.now);
            throw_now = unresolved_throw(pair.now, coarse_spacing);
            throw_before = unresolved_throw(pair.before, coarse_spacing);
            if blend != 0.0 {
                let b = anchor + ceil(coarse) * coarse_spacing;
                let after = cache_sample(b, body, true, CACHE_RING_EDGE);
                pair.now.displacement = mix(pair.now.displacement, after.now.displacement, blend);
                pair.now.variance = mix(pair.now.variance, after.now.variance, blend);
                face = mix(face, rendered_breaking_face(after.now), blend);
                pair.roof = mix(pair.roof, after.roof, blend);
                pair.horizon = mix(pair.horizon,after.horizon,blend);
                pair.drift = mix(pair.drift,after.drift,blend);
                throw_now = mix(throw_now, unresolved_throw(after.now, coarse_spacing), blend);
                pair.now.short_weight = mix(pair.now.short_weight, after.now.short_weight, blend);
                pair.before.displacement = mix(pair.before.displacement, after.before.displacement, blend);
                pair.before.short_weight = mix(pair.before.short_weight, after.before.short_weight, blend);
                throw_before = mix(throw_before, unresolved_throw(after.before, coarse_spacing), blend);
            }
        } else {
            pair = cache_sample(point, body, true, CACHE_REST);
            face = rendered_breaking_face(pair.now);
            throw_now = unresolved_throw(pair.now, spacing);
            throw_before = unresolved_throw(pair.before, spacing);
        }
        // Preserve the ordinary field bit-for-bit. The transect uses a
        // byte each for the two [0,1] gains and horizons, keeping 48 B.
        let weights = vec2(pair.now.short_weight, pair.before.short_weight);
        var film = bitcast<vec2<u32>>(weights);
        var status=1.0+face;
        if surf.coarse.w > 0.0 {
            status=bitcast<f32>(pack2x16float(vec2(pair.drift,status)));
            film = vec2(pack4x8unorm(vec4(weights,pair.horizon)), pack4x8snorm(pair.roof));
        }
        result = CacheSample(vec4(pair.now.displacement, status), vec4(pair.before.displacement, pair.now.variance),
            film,
            vec2(pack2x16float(throw_now), pack2x16float(throw_before)));
    }
    cache[i] = result;
}
