// The light the probes hold at a point on a surface. Both the forward light step and the light at a
// ray's hit call `probe_irradiance(world_position, normal, seen_from, fallback_sky)`.
//
// Expects `probe_volume`, `atlas.wgsl` and `alone.wgsl` or `in_quad.wgsl`, which hold that function and say how
// many of the eight probes round a place one invocation reads (`read_wgsl`).

const PROBE_STATE_NEW: u32 = 0u;
const PROBE_STATE_ACTIVE: u32 = 1u;
// The weight that says a new volume has no light yet. It outweighs whatever else the probes add up to.
const PROBE_NONE_YET: f32 = -1e6;

fn probe_rem_euclid(a: i32, b: i32) -> u32 {
    let r = a % b;
    return u32(select(r + b, r, r >= 0));
}

struct ProbeCascadeSample {
    irradiance: vec3<f32>,
    valid: bool,
    outer_blend: f32,
}

// How far in front of a surface a probe has to stand to count in full, to the spacing of its grid. A
// probe moves this far out from what it stands by. Every probe in front then weighs what its place in
// the grid says. One that skims the surface or stands behind it fades out, so that the light does not
// break where one takes over from the next.
const PROBE_CLEAR: f32 = 0.15;
// The spread of the test for what a probe sees, to the spacing squared. It allows for the blur of a
// 10x10 map in a corner of a room, and in the finest grid stays below the thickness of a wall.
const PROBE_SEEN_SPREAD: f32 = 0.004;
// A place whose probes weigh less than this together, to the spacing, is all but out of their sight, and
// is looked for once more. In the corner of a room turned to the grid all eight may stand outside, in the
// daylight. There a probe out of sight or behind the surface has a share of its weight that is far below
// that of any other, and still a weight: in a tight corner the one that comes nearest to seeing the
// place lights it.
const PROBE_UNSEEN_SHARE: f32 = 0.001;
const PROBE_HARDLY_SEEN: f32 = 0.004;
// How many metres towards the eye a place is looked for. The eye is on the lit side of whatever it sees, and
// so is every place on the way to it, however thin the wall behind.
const PROBE_TOWARDS_EYE: f32 = 0.5;
// A probe outside the corner of a hall sees past the edge of the building by a quarter of its distance, which
// is metres in a grid as coarse as this one and those after it. There a place is also looked for this far
// towards the eye, to the spacing. That finds the probes in the hall, but what stands beside the way to the eye
// draws an edge on the wall. So it counts only where the light of the first is far brighter, as daylight is in
// a room: from the first of these ratios on, and alone from the second, both of square roots.
const PROBE_COARSE: u32 = 1u;
const PROBE_FURTHER: f32 = 0.75;
const PROBE_LEAKS: vec2<f32> = vec2<f32>(1.5, 2.5);

// A probe's number in its cascade.
fn probe_number(storage: vec3<u32>) -> u32 {
    return (storage.y * PROBE_GRID.z + storage.z) * PROBE_GRID.x + storage.x;
}

struct ProbesAround {
    // The lowest of the eight, and how far a place lies from it to the next along each axis.
    cell: vec3<i32>,
    alpha: vec3<f32>,
    // Where the lowest is stored, and the next along each axis.
    first: vec3<u32>,
    next: vec3<u32>,
}

// The eight probes of a cascade round a place, or those at the edge of its grid for one past it.
fn probes_around(cascade_idx: u32, place: vec3<f32>) -> ProbesAround {
    let c = probe_volume.cascades[cascade_idx];
    let dims = PROBE_GRID;
    let last = vec3<f32>(dims - vec3<u32>(1u));
    let rel = clamp(place / c.spacing - (vec3<f32>(c.origin_cell) + vec3<f32>(0.5)), vec3<f32>(0.0), last);
    let base = min(floor(rel), last - vec3<f32>(1.0));
    let cell = c.origin_cell + vec3<i32>(base);
    let first = vec3<u32>(
        probe_rem_euclid(cell.x, i32(dims.x)),
        probe_rem_euclid(cell.y, i32(dims.y)),
        probe_rem_euclid(cell.z, i32(dims.z)),
    );
    return ProbesAround(cell, rel - base, first, select(first + 1u, vec3<u32>(0u), first + 1u == dims));
}

// How much a probe counts for a place by how well it sees it. Majercik 2019 crush threshold: what is mostly
// out of sight counts for next to nothing, and at least for `unseen`.
fn probe_seen(cascade_idx: u32, number: u32, from_probe: vec3<f32>, unseen: f32) -> f32 {
    let spacing = probe_volume.cascades[cascade_idx].spacing;
    let spread = spacing * spacing * PROBE_SEEN_SPREAD;
    let distance = max(length(from_probe), 1e-4);
    let past = max(distance - probe_sees(cascade_idx, number, from_probe / distance), 0.0);
    let chance = spread / (spread + past * past);
    let seen = chance * chance * chance;
    return select(max(seen * 25.0, unseen) * seen * seen, seen, seen >= 0.2);
}

// The light of the probes round a place: of those that see it, and of those that see the one further towards
// the eye. Both are in the atlas's encoding and times the sum of the weights, which is in `w`.
struct ProbeLight {
    at: vec4<f32>,
    further: vec4<f32>,
}

// The light at a point on a surface from the eight probes round `place`, which is out along the
// surface's normal. Each probe counts by how near it is, by how well it sees `seen_at`, and by how much
// open space it has on the side it speaks for: one close to a thing holds the light of that thing. The sum
// of the weights is below 0 where a probe of a new volume has no light yet. `unseen` is what a probe out of
// sight or behind the surface keeps of its weight. At 0 it costs little, and most places have some that
// are. A coarse grid also asks who sees `further`. Invocations that share a place each read some of its
// probes, and all have the sum.
fn probe_gather(
    together: bool,
    cascade_idx: u32,
    world_position: vec3<f32>,
    normal: vec3<f32>,
    place: vec3<f32>,
    seen_at: vec3<f32>,
    further: vec3<f32>,
    unseen: f32,
) -> ProbeLight {
    let around = probes_around(cascade_idx, place);
    let spacing = probe_volume.cascades[cascade_idx].spacing;
    let new_volume = probe_volume.cascades[3].reset != 0u;
    let both = cascade_idx >= PROBE_COARSE && unseen == 0.0;
    let facing = probe_oct_encode(normal);
    var sum = ProbeLight(vec4<f32>(0.0), vec4<f32>(0.0));
    let share = probe_share(together);
    let turns = 8u / share.y;
    for (var turn = 0u; turn < turns; turn++) {
        let i = share.x + turn * share.y;
        let off = vec3<i32>(i32(i & 1u), i32((i >> 1u) & 1u), i32((i >> 2u) & 1u));
        let storage = select(around.first, around.next, off == vec3<i32>(1));
        let number = probe_number(storage);
        let stands = probe_volume.places[cascade_idx * PROBES_IN_CASCADE + number];
        let kind = probe_kind(stands);
        if kind != PROBE_STATE_ACTIVE {
            // The first of a new volume's probes to fill may stand in the daylight round a closed room.
            if new_volume && kind == PROBE_STATE_NEW {
                sum.at.w = PROBE_NONE_YET;
                break;
            }
            continue;
        }
        let probe = (vec3<f32>(around.cell + off) + vec3<f32>(0.5)) * spacing + probe_offset(stands, spacing);
        let near = mix(vec3<f32>(1.0) - around.alpha, around.alpha, vec3<f32>(off));
        let ahead = clamp(dot(probe - world_position, normal) / (PROBE_CLEAR * spacing), unseen, 1.0);
        if ahead <= 0.0 {
            continue;
        }

        var weights = vec2<f32>(probe_seen(cascade_idx, number, seen_at - probe, unseen), 0.0);
        if both {
            weights.y = probe_seen(cascade_idx, number, further - probe, unseen);
        }
        weights *= near.x * near.y * near.z * ahead;
        if unseen == 0.0 && max(weights.x, weights.y) < 1e-6 {
            continue;
        }

        let held = probe_held(cascade_idx, probe_light_tile(number), PROBE_LIGHT_SIDE, facing);
        let light = vec4<f32>(max(held.rgb, vec3<f32>(0.0)), 1.0) * max(held.a, 0.0);
        sum.at += light * weights.x;
        sum.further += light * weights.y;
    }
    sum.at = probe_whole(together, sum.at);
    if both {
        sum.further = probe_whole(together, sum.further);
    }
    return sum;
}

fn probe_sample_cascade(
    together: bool,
    cascade_idx: u32,
    world_position: vec3<f32>,
    normal: vec3<f32>,
    seen_from: vec3<f32>,
) -> ProbeCascadeSample {
    let c = probe_volume.cascades[cascade_idx];
    // Normal bias stays below 0.2 m on cascade 0 so points on thin walls never
    // bias through to the other side, while keeping concave corners well inside.
    let biased = world_position + normal * (PROBE_NORMAL_BIAS * c.spacing + 0.04);
    let rel = biased / c.spacing - (vec3<f32>(c.origin_cell) + vec3<f32>(0.5));
    let margin = min(rel, vec3<f32>(PROBE_GRID - vec3<u32>(1u)) - rel);
    let min_margin = min(margin.x, min(margin.y, margin.z));
    if min_margin < 0.0 {
        return ProbeCascadeSample(vec3<f32>(0.0), false, 1.0);
    }
    let to_eye = seen_from - world_position;
    let away = length(to_eye);
    let on_the_way = min(vec3<f32>(PROBE_TOWARDS_EYE, PROBE_FURTHER * c.spacing, c.spacing), vec3<f32>(0.5 * away));
    let steps = on_the_way / max(away, 1e-6);

    let outer_blend = clamp(1.0 - min_margin, 0.0, 1.0);
    let coarse = cascade_idx >= PROBE_COARSE;
    let found = probe_gather(
        together, cascade_idx, world_position, normal, biased, biased + to_eye * steps.x, biased + to_eye * steps.y, 0.0);
    if found.at.w < 0.0 {
        return ProbeCascadeSample(vec3<f32>(0.0), true, outer_blend);
    }
    var sum = select(found.at, found.further, coarse);
    let hardly = PROBE_HARDLY_SEEN * c.spacing;
    if probe_any(together, sum.w < hardly) {
        // Nothing stands between a place and the eye, so the probes a step nearer to it are on the lit side.
        let nearer = biased + to_eye * steps.z;
        let around = probe_gather(together, cascade_idx, world_position, normal, nearer, nearer, nearer, PROBE_UNSEEN_SHARE);
        sum += max(around.at, vec4<f32>(0.0)) * max(1.0 - sum.w / hardly, 0.0);
        if probe_any(together, sum.w < 1e-30) {
            // The next grid has the light where every probe is inside a thing. In a volume that is new as a
            // whole that grid is as empty, and a point is dark until its own probes have light.
            return ProbeCascadeSample(vec3<f32>(0.0), false, outer_blend);
        }
    }
    if coarse && found.at.w >= hardly {
        let luminance = vec3<f32>(0.2126, 0.7152, 0.0722);
        let lit = found.at / found.at.w;
        let sure = sum / max(sum.w, 1e-30);
        let ratio = dot(lit.rgb, luminance) / max(dot(sure.rgb, luminance), 1e-6);
        sum = mix(lit, sure, smoothstep(PROBE_LEAKS.x, PROBE_LEAKS.y, ratio));
    }
    let encoded = sum.rgb / sum.w;
    return ProbeCascadeSample(encoded * encoded, true, outer_blend);
}

// Fraction of open sky lighting at a point, used to dim environment reflections indoors.
fn probe_open_sky(far_field: vec3<f32>, sky: vec3<f32>) -> f32 {
    let sky_lum = dot(sky, vec3<f32>(0.2126, 0.7152, 0.0722));
    if sky_lum <= 1e-4 {
        return 1.0;
    }
    let far_lum = dot(far_field, vec3<f32>(0.2126, 0.7152, 0.0722));
    return clamp(far_lum / sky_lum, 0.0, 1.0);
}

// The light that reaches a surface from everywhere but the Sun and the lamps. `seen_from` is the eye, or
// where the ray started that met the surface. `together` is whether other invocations read some of the probes.
// It is written out at each call and never handed on from a value, so that each has a loop of its own length.
fn probe_irradiance_by(
    together: bool,
    world_position: vec3<f32>,
    normal: vec3<f32>,
    seen_from: vec3<f32>,
    fallback_sky: vec3<f32>,
) -> vec3<f32> {
    var result = fallback_sky;
    var found = false;
    // How much of the next cascade shows at the edge of the first that holds the point.
    var outer_share = 0.0;

    // The lookup is written once, for the cascade that holds the point and for the one past it.
    for (var c = 0u; c < 4u; c = c + 1u) {
        let sample = probe_sample_cascade(together, c, world_position, normal, seen_from);
        if found {
            result = mix(result, select(fallback_sky, sample.irradiance, sample.valid), outer_share);
            outer_share = 0.0;
            break;
        }
        if sample.valid {
            result = sample.irradiance;
            found = true;
            outer_share = sample.outer_blend;
            if outer_share <= 0.0 {
                break;
            }
        }
    }
    // Past the last cascade there is only the sky.
    return mix(result, fallback_sky, outer_share);
}
