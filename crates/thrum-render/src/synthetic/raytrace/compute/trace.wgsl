// Rays through the scene's trees, for a device whose hardware traces none.
//
// A ray goes down both levels in one loop with one stack: past the scene's things, and into the
// triangles of a mesh it comes to. It answers what any ray may ask, what it meets first and whether
// it meets anything, and knows nothing of who asks.
//
// Expects `ray_nodes`, `ray_things`, `ray_triangles` and `ray_hit_config`, whose `flags.z` is the
// node that every ray starts from.

struct RayBranch {
    low: vec3<f32>,
    // A node, or a leaf's first item with RAY_LEAF and how many more it holds.
    leads_to: u32,
    high: vec3<f32>,
    padding: u32,
}

struct RayNode {
    branches: array<RayBranch, 2>,
}

struct RayThing {
    // The rows that take a place in the world to the shape's own space.
    to_shape: array<vec4<f32>, 3>,
    color: vec3<f32>,
    // The mesh's first node.
    shape: u32,
    emission: vec3<f32>,
    // The rays that see it, then its kind, whether it is a sheet and whether it is a lamp's body, and from
    // RAY_MOTION_SHIFT how it moves.
    flags: u32,
    // How far out a turned solid is at each height: x² + z² is at most profile · (1, y, y²).
    profile: vec3<f32>,
    triangles: u32,
}

const RAY_LEAF: u32 = 0x80000000u;
const RAY_MORE_SHIFT: u32 = 28u;
const RAY_ITEM: u32 = 0x0fffffffu;
const RAY_THING_TURNED: u32 = 0x100u;
const RAY_THING_MESH: u32 = 0x200u;
const RAY_THING_SHEET: u32 = 0x400u;
const RAY_THING_LAMP: u32 = 0x800u;
// On the stack where a ray leaves a mesh. It leads to no node or leaf.
const RAY_OUT: u32 = 0x7fffffffu;
const RAY_NOTHING: u32 = 0xffffffffu;
const RAY_MISSES: f32 = 1e30;
// The root over both trees, `DEEPEST` of compute/tree.rs for each level, and the way out of a mesh.
const RAY_STACK: u32 = 50u;
// More than any tree takes. A fault in one then costs a wrong ray and not the device.
const RAY_MOST_STEPS: u32 = 4096u;
// How far past its edges a triangle still stops a ray, to its size, so that none slips between two.
const RAY_EDGE: f32 = 1e-4;

struct RayPath {
    distance: f32,
    // What it meets, or RAY_NOTHING.
    thing: u32,
    front_face: bool,
    // Of the surface it meets, in the shape's own space, of any length and to either side.
    normal: vec3<f32>,
}

fn ray_inverse(direction: vec3<f32>) -> vec3<f32> {
    let least = select(vec3<f32>(-1e-20), vec3<f32>(1e-20), direction >= vec3<f32>(0.0));
    return 1.0 / select(direction, least, abs(direction) < vec3<f32>(1e-20));
}

// How far along the ray a box starts, or RAY_MISSES.
fn ray_box(low: vec3<f32>, high: vec3<f32>, origin: vec3<f32>, inverse: vec3<f32>, reach: f32) -> f32 {
    let a = (low - origin) * inverse;
    let b = (high - origin) * inverse;
    let near = min(a, b);
    let far = max(a, b);
    let enter = max(max(near.x, near.y), max(near.z, 0.0));
    let leave = min(min(far.x, far.y), min(far.z, reach));
    return select(RAY_MISSES, enter, enter <= leave * 1.000001);
}

// What a ray meets of a box or a turned solid that fills -1 to 1 in its own space. The distance is
// along the ray in the world, whose length the way into this space keeps.
fn ray_solid(origin: vec3<f32>, along: vec3<f32>, thing: u32, reach: f32) -> RayPath {
    let nothing = RayPath(reach, RAY_NOTHING, false, vec3<f32>(0.0));
    let inverse = ray_inverse(along);
    let a = (vec3<f32>(-1.0) - origin) * inverse;
    let b = (vec3<f32>(1.0) - origin) * inverse;
    let near = min(a, b);
    let far = max(a, b);
    var enter = max(max(near.x, near.y), near.z);
    var leave = min(min(far.x, far.y), far.z);
    if enter > leave || leave <= 0.0 || enter >= reach {
        return nothing;
    }
    if (ray_things[thing].flags & RAY_THING_TURNED) == 0u {
        let front = enter >= 0.0;
        let face = select(far == vec3<f32>(leave), near == vec3<f32>(enter), front);
        let distance = select(leave, enter, front);
        if distance >= reach {
            return nothing;
        }
        return RayPath(distance, thing, front, select(vec3<f32>(0.0), vec3<f32>(1.0), face));
    }
    // From where the ray comes to the box, so that a small thing far away loses nothing to rounding.
    let start = max(enter, 0.0);
    let here = origin + along * start;
    let low = near.y - start;
    let high = far.y - start;
    let profile = ray_things[thing].profile;
    let bend = 0.5 * profile.y + profile.z * here.y;
    var square = dot(along.xz, along.xz) - profile.z * along.y * along.y;
    let least = 1e-7 * dot(along, along);
    square = select(square, least, abs(square) < least);
    let half = dot(here.xz, along.xz) - along.y * bend;
    let rest = dot(here.xz, here.xz) - profile.x - here.y * (profile.y + profile.z * here.y);
    let inner = half * half - square * rest;
    if inner < 0.0 && square > 0.0 {
        return nothing;
    }
    let sum = -half - select(-1.0, 1.0, half >= 0.0) * sqrt(max(inner, 0.0));
    let one = sum / square;
    let other = select(rest / sum, one, sum == 0.0);
    let first = min(one, other);
    let last = max(one, other);
    // A line through a cone, steeper than its side, is out of it between the two. The other cone
    // that the formula knows is past the tip.
    let before = square < 0.0 && low <= first;
    enter = select(max(low, select(first, last, square < 0.0)), low, before);
    leave = select(min(high, select(last, high, square < 0.0)), min(high, first), before);
    if enter > leave || leave + start <= 0.0 {
        return nothing;
    }
    let front = enter + start >= 0.0;
    let distance = select(leave, enter, front);
    if distance + start >= reach {
        return nothing;
    }
    let point = here + along * distance;
    let side = vec3<f32>(point.x, -0.5 * profile.y - profile.z * point.y, point.z);
    let flat = distance == select(high, low, front);
    return RayPath(distance + start, thing, front, select(side, vec3<f32>(0.0, 1.0, 0.0), flat));
}

// Take a ray down the trees: to what it meets first, or with `any` to whatever stands in its way.
fn ray_walk(origin: vec3<f32>, direction: vec3<f32>, reach: f32, rays: u32, any: bool) -> RayPath {
    var best = RayPath(reach, RAY_NOTHING, false, vec3<f32>(0.0));
    var stack: array<u32, RAY_STACK>;
    var held = 0u;
    let world_inverse = ray_inverse(direction);
    // The ray in the world, or in the space of the mesh it is in.
    var here = origin;
    var along = direction;
    var inverse = world_inverse;
    var mesh = RAY_NOTHING;
    var nodes = 0u;
    var at = ray_hit_config.flags.z;
    for (var step = 0u; step < RAY_MOST_STEPS; step += 1u) {
        var down = false;
        if (at & RAY_LEAF) == 0u {
            let node = ray_nodes[nodes + at];
            let first = ray_box(node.branches[0].low, node.branches[0].high, here, inverse, best.distance);
            let second = ray_box(node.branches[1].low, node.branches[1].high, here, inverse, best.distance);
            down = min(first, second) < RAY_MISSES;
            if max(first, second) < RAY_MISSES {
                stack[held] = select(node.branches[0].leads_to, node.branches[1].leads_to, first <= second);
                held += 1u;
            }
            at = select(node.branches[1].leads_to, node.branches[0].leads_to, first <= second);
        } else if mesh == RAY_NOTHING {
            let thing = at & RAY_ITEM;
            let flags = ray_things[thing].flags;
            if (flags & rays) != 0u {
                let place = vec4<f32>(origin, 1.0);
                let rows = ray_things[thing].to_shape;
                let local = vec3<f32>(dot(rows[0], place), dot(rows[1], place), dot(rows[2], place));
                let onward = vec3<f32>(
                    dot(rows[0].xyz, direction),
                    dot(rows[1].xyz, direction),
                    dot(rows[2].xyz, direction),
                );
                if (flags & RAY_THING_MESH) != 0u {
                    stack[held] = RAY_OUT;
                    held += 1u;
                    here = local;
                    along = onward;
                    inverse = ray_inverse(onward);
                    mesh = thing;
                    nodes = ray_things[thing].shape;
                    at = 0u;
                    down = true;
                } else {
                    let met = ray_solid(local, onward, thing, best.distance);
                    if met.thing != RAY_NOTHING {
                        best = met;
                        if any { return best; }
                    }
                }
            }
        } else {
            let start = ray_things[mesh].triangles + (at & RAY_ITEM);
            let end = start + ((at >> RAY_MORE_SHIFT) & 7u);
            for (var triangle = start; triangle <= end; triangle += 1u) {
                let corner = ray_triangles[triangle][0].xyz;
                let one = ray_triangles[triangle][1].xyz;
                let two = ray_triangles[triangle][2].xyz;
                let across = cross(along, two);
                let turn = dot(one, across);
                if turn == 0.0 { continue; }
                let scale = 1.0 / turn;
                let offset = here - corner;
                let u = dot(offset, across) * scale;
                let around = cross(offset, one);
                let v = dot(along, around) * scale;
                let distance = dot(two, around) * scale;
                if min(u, v) < -RAY_EDGE || u + v > 1.0 + RAY_EDGE || distance <= 0.0
                    || distance >= best.distance {
                    continue;
                }
                // The faces of a mesh turn left seen from outside, and `turn` is above zero there.
                best = RayPath(distance, mesh, turn > 0.0, cross(one, two));
                if any { return best; }
            }
        }
        if down { continue; }
        if held == 0u { return best; }
        held -= 1u;
        at = stack[held];
        if at == RAY_OUT {
            here = origin;
            along = direction;
            inverse = world_inverse;
            mesh = RAY_NOTHING;
            nodes = 0u;
            if held == 0u { return best; }
            held -= 1u;
            at = stack[held];
        }
    }
    return best;
}

fn ray_first(origin: vec3<f32>, direction: vec3<f32>, reach: f32) -> RayMet {
    let path = ray_walk(origin, direction, reach, RAY_HIT_REFLECTED_MASK, false);
    if path.thing == RAY_NOTHING {
        return RayMet(false, true, false, false, 0u, reach, vec3<f32>(0.0), vec3<f32>(0.0), vec3<f32>(0.0));
    }
    let rows = ray_things[path.thing].to_shape;
    let facing = path.normal.x * rows[0].xyz + path.normal.y * rows[1].xyz + path.normal.z * rows[2].xyz;
    let normal = normalize(select(facing, -facing, dot(facing, direction) > 0.0));
    let sheet = (ray_things[path.thing].flags & RAY_THING_SHEET) != 0u;
    let lamp = (ray_things[path.thing].flags & RAY_THING_LAMP) != 0u;
    let motion = ray_things[path.thing].flags >> RAY_MOTION_SHIFT;
    return RayMet(true, path.front_face, sheet, lamp, motion, path.distance, normal,
        ray_things[path.thing].color, ray_things[path.thing].emission);
}

fn ray_blocked(origin: vec3<f32>, toward: vec3<f32>, reach: f32) -> bool {
    return ray_walk(origin, toward, reach, RAY_HIT_CAST_SHADOW_MASK, true).thing != RAY_NOTHING;
}
