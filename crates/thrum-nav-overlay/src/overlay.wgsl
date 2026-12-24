// The navigation overlay: tile grid draped on scene depth, translucent polygons, outlines, portals,
// and a path ribbon with corner markers. Reads scene depth; writes only scene colour.

struct View {raster:mat4x4<f32>,previous:mat4x4<f32>,camera:vec4<f32>,exposure:vec4<f32>,unjittered:mat4x4<f32>,extra:vec4<u32>}
struct Aux {inverse:mat4x4<f32>,extent:vec4<f32>,near_far:vec4<f32>,time:vec4<f32>,flags:vec4<u32>,rectangle:vec4<f32>}
@group(0) @binding(0) var<uniform> view:View;
@group(0) @binding(1) var<uniform> aux:Aux;
@group(1) @binding(0) var scene_depth: texture_depth_2d;

struct OverlayParams {
    usable: vec4<f32>,
    queued: vec4<f32>,
    absent: vec4<f32>,
    // Wash alpha of a usable, queued and absent square, and the outline's half width in pixels.
    wash: vec4<f32>,
    // Fraction of the distance pulled towards the camera, and 1 to take exposure from the view.
    placement: vec4<f32>,
    // The render extent in pixels and its reciprocals, for the vertex stage, which cannot read `aux`.
    extent: vec4<f32>,
}
@group(2) @binding(0) var<uniform> params: OverlayParams;
@group(2) @binding(1) var<uniform> overlay_exposure: vec4<f32>;

struct TileHeader {
    origin: vec2<f32>,
    size: vec2<f32>,
    count: vec2<u32>,
    padding: vec2<u32>,
}
struct OverlayTiles {
    header: TileHeader,
    states: array<u32>,
}
@group(3) @binding(0) var<storage, read> tiles: OverlayTiles;

// Scene storage units of a colour meant to be seen as is after exposure.
fn display_scale() -> f32 {
    if params.placement.y > 0.5 {
        let scale = view.exposure.x * view.exposure.y;
        return select(view.exposure.x, scale, scale > 0.0);
    }
    return overlay_exposure.x * overlay_exposure.y;
}

fn shade(colour: vec4<f32>) -> vec4<f32> {
    return vec4(colour.rgb * display_scale(), colour.a);
}

fn placed(p: vec3<f32>) -> vec4<f32> {
    let pulled = p + (view.camera.xyz - p) * params.placement.x;
    return view.raster * vec4(pulled, 1.0);
}

// Reverse depth: a nearer surface has the greater depth.
fn hidden(position: vec4<f32>) -> bool {
    let depth = textureLoad(scene_depth, vec2<i32>(position.xy), 0);
    return position.z < depth;
}

fn to_pixels(clip: vec4<f32>) -> vec2<f32> {
    return clip.xy / clip.w * 0.5 * params.extent.xy;
}

// ---- Tile grid ----

struct GridOut { @builtin(position) position: vec4<f32> }

@vertex fn grid_vertex(@builtin(vertex_index) index: u32) -> GridOut {
    let uv = vec2(f32((index << 1u) & 2u), f32(index & 2u));
    return GridOut(vec4(uv * 2.0 - 1.0, 0.0, 1.0));
}

fn world_at(pixel: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(aux.extent.xy);
    let at = clamp(pixel, vec2(0), size - vec2(1));
    let depth = textureLoad(scene_depth, at, 0);
    let uv = (vec2<f32>(at) + 0.5) * aux.extent.zw;
    // The scene rasterised with a jittered projection; the inverse is the unjittered one.
    let jitter = vec2(2.0, -2.0) * view.exposure.zw * aux.extent.zw;
    let ndc = vec2(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0) - jitter;
    let world = aux.inverse * vec4(ndc, depth, 1.0);
    return vec4(world.xyz / world.w, depth);
}

fn nearer_step(centre: vec4<f32>, before: vec4<f32>, after: vec4<f32>) -> vec3<f32> {
    let back = centre.xyz - before.xyz;
    let ahead = after.xyz - centre.xyz;
    return select(back, ahead, dot(ahead, ahead) < dot(back, back));
}

/// A square's state word; squares beyond the grid read as unlisted.
fn state_at(square: vec2<i32>) -> u32 {
    let count = vec2<i32>(tiles.header.count);
    if any(square < vec2(0)) || any(square >= count) { return 3u; }
    return tiles.states[u32(square.y * count.x + square.x)];
}

@fragment fn grid_fragment(input: GridOut) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(input.position.xy);
    let centre = world_at(pixel);
    // Sky, and the space beyond the grid.
    if centre.w <= 0.0 || tiles.header.count.x == 0u { discard; }
    let grid = (centre.xz - tiles.header.origin) / tiles.header.size;
    let cell = floor(grid);
    if any(cell < vec2(0.0)) || any(cell >= vec2<f32>(tiles.header.count)) { discard; }
    let square = vec2<i32>(cell);
    let state = state_at(square);
    // A usable tile's edges are its mesh's tile edges, drawn at mesh height: the drape shows only
    // tiles without a mesh, so it never doubles them or lands on solids standing on the mesh.
    if state == 0u || state > 2u { discard; }
    // World movement across one pixel, from whichever neighbour lies on the same surface.
    let dx = nearer_step(centre, world_at(pixel - vec2(1, 0)), world_at(pixel + vec2(1, 0)));
    let dy = nearer_step(centre, world_at(pixel - vec2(0, 1)), world_at(pixel + vec2(0, 1)));
    let along = grid - cell;
    var edge = min(along, 1.0 - along) * tiles.header.size;
    // The side shared with a usable tile belongs to that tile's mesh edge.
    let side = select(vec2(1), vec2(-1), along < vec2(0.5));
    if state_at(square + vec2(side.x, 0)) == 0u { edge.x = 1e9; }
    if state_at(square + vec2(0, side.y)) == 0u { edge.y = 1e9; }
    let x_pixels = edge.x / max(length(vec2(dx.x, dy.x)), 1e-6);
    let z_pixels = edge.y / max(length(vec2(dx.z, dy.z)), 1e-6);
    let distance = min(x_pixels, z_pixels);
    let half_width = params.wash.w;
    let line = clamp(half_width + 0.5 - distance, 0.0, 1.0);
    var colour = params.usable;
    var wash = params.wash.x;
    if state == 1u { colour = params.queued; wash = params.wash.y; }
    if state == 2u { colour = params.absent; wash = params.wash.z; }
    // Ground faces only: a wall or an obstacle's side keeps no grid.
    let normal = cross(dx, dy);
    let up = abs(normal.y) / max(length(normal), 1e-12);
    let alpha = max(line * colour.a, wash) * smoothstep(0.3, 0.55, up);
    if alpha <= 0.0 { discard; }
    return shade(vec4(colour.rgb, alpha));
}

// ---- Polygons ----

struct FillOut {
    @builtin(position) position: vec4<f32>,
    @location(0) colour: vec4<f32>,
}

@vertex fn fill_vertex(@location(0) position: vec3<f32>, @location(1) colour: vec4<f32>) -> FillOut {
    return FillOut(placed(position), colour);
}

@fragment fn fill_fragment(input: FillOut) -> @location(0) vec4<f32> {
    if hidden(input.position) { discard; }
    return shade(input.colour);
}

// ---- Lines and markers ----

struct LineIn {
    @location(0) a: vec3<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) b: vec3<f32>,
    @location(3) widths: u32,
}

struct LineOut {
    @builtin(position) position: vec4<f32>,
    @location(0) colour: vec4<f32>,
    // Pixels from the centre line across, and along from the near end for a marker.
    @location(1) offset: vec2<f32>,
    @location(2) @interpolate(flat) half_width: f32,
}

const NEAR_W: f32 = 0.01;

fn half_pixels(widths: u32) -> f32 { return f32(widths & 0xffffu) / 16.0; }
fn half_metres(widths: u32) -> f32 { return f32(widths >> 16u) / 1000.0; }

// Pixels covered by a world offset at a point already in clip space.
fn offset_pixels(clip: vec4<f32>, point: vec3<f32>, offset: vec3<f32>) -> f32 {
    let moved = placed(point + offset);
    if clip.w < NEAR_W || moved.w < NEAR_W { return 0.0; }
    return length(to_pixels(moved) - to_pixels(clip));
}

@vertex fn line_vertex(@builtin(vertex_index) index: u32, input: LineIn) -> LineOut {
    var alongs = array(0.0, 1.0, 0.0, 0.0, 1.0, 1.0);
    var acrosses = array(-1.0, -1.0, 1.0, 1.0, -1.0, 1.0);
    let along = alongs[index];
    let across = acrosses[index];
    var a = placed(input.a);
    var b = placed(input.b);
    if a.w < NEAR_W && b.w < NEAR_W {
        return LineOut(vec4(0.0, 0.0, -1.0, 1.0), input.colour, vec2(0.0), 0.0);
    }
    // Keep the part in front of the camera.
    if a.w < NEAR_W { a = mix(a, b, (NEAR_W - a.w) / (b.w - a.w)); }
    if b.w < NEAR_W { b = mix(b, a, (NEAR_W - b.w) / (a.w - b.w)); }
    let run = to_pixels(b) - to_pixels(a);
    let direction = select(vec2(1.0, 0.0), normalize(run), dot(run, run) > 1e-12);
    let normal = vec2(-direction.y, direction.x);
    // A world width, measured flat across the segment, where it covers more than the pixel width.
    let flat_run = vec3(input.b.x - input.a.x, 0.0, input.b.z - input.a.z);
    let side = select(vec3(1.0, 0.0, 0.0), normalize(vec3(-flat_run.z, 0.0, flat_run.x)),
        dot(flat_run, flat_run) > 1e-12) * half_metres(input.widths);
    let end = select(a, b, along > 0.5);
    let point = select(input.a, input.b, along > 0.5);
    let half_width = max(half_pixels(input.widths), offset_pixels(end, point, side));
    let reach = half_width + 1.0;
    let shift = (normal * across * reach + direction * (along * 2.0 - 1.0) * half_width)
        * 2.0 * params.extent.zw * end.w;
    return LineOut(vec4(end.xy + shift, end.zw), input.colour, vec2(across * reach, 0.0),
        half_width);
}

@fragment fn line_fragment(input: LineOut) -> @location(0) vec4<f32> {
    if hidden(input.position) { discard; }
    let coverage = clamp(input.half_width + 0.5 - abs(input.offset.x), 0.0, 1.0);
    if coverage <= 0.0 { discard; }
    return shade(vec4(input.colour.rgb, input.colour.a * coverage));
}

@vertex fn marker_vertex(@builtin(vertex_index) index: u32, input: LineIn) -> LineOut {
    var corners = array(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0),
        vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0));
    let local = corners[index];
    let centre = placed(input.a);
    if centre.w < NEAR_W {
        return LineOut(vec4(0.0, 0.0, -1.0, 1.0), input.colour, vec2(0.0), 0.0);
    }
    let toward = view.camera.xyz - input.a;
    let sideways = vec3(-toward.z, 0.0, toward.x);
    let side = select(vec3(1.0, 0.0, 0.0), normalize(sideways), dot(sideways, sideways) > 1e-12)
        * half_metres(input.widths);
    let radius = max(half_pixels(input.widths), offset_pixels(centre, input.a, side));
    let reach = radius + 1.0;
    let shift = local * reach * 2.0 * params.extent.zw * centre.w;
    return LineOut(vec4(centre.xy + shift, centre.zw), input.colour, local * reach, radius);
}

@fragment fn marker_fragment(input: LineOut) -> @location(0) vec4<f32> {
    if hidden(input.position) { discard; }
    let distance = length(input.offset);
    let coverage = clamp(input.half_width + 0.5 - distance, 0.0, 1.0);
    if coverage <= 0.0 { discard; }
    // A white rim two pixels wide round the fill.
    let rim = clamp(distance - (input.half_width - 2.5), 0.0, 1.0);
    let colour = mix(input.colour.rgb, vec3(1.0), rim);
    return shade(vec4(colour, input.colour.a * coverage));
}

// ---- Marks: lines and dots, each of its own colour in a dark casing ----

fn mark(input: LineOut, distance: f32) -> vec4<f32> {
    let coverage = clamp(input.half_width + 0.5 - distance, 0.0, 1.0);
    if coverage <= 0.0 { discard; }
    let casing = clamp(distance - (input.half_width - 1.5), 0.0, 1.0);
    let colour = mix(input.colour.rgb, vec3(0.012), casing);
    // What is hidden shows through, fainter.
    let seen = select(1.0, 0.4, hidden(input.position));
    return shade(vec4(colour, input.colour.a * coverage * seen));
}

@fragment fn mark_line_fragment(input: LineOut) -> @location(0) vec4<f32> {
    return mark(input, abs(input.offset.x));
}

@fragment fn mark_dot_fragment(input: LineOut) -> @location(0) vec4<f32> {
    return mark(input, length(input.offset));
}

// ---- Solids: opaque, depth-tested and written in their own pass before the overlay ----

struct SolidOut {
    @builtin(position) position: vec4<f32>,
    @location(0) colour: vec4<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) current: vec4<f32>,
    @location(3) previous: vec4<f32>,
}

@vertex fn solid_vertex(@location(0) position: vec3<f32>, @location(1) colour: vec4<f32>,
    @location(2) normal: vec3<f32>) -> SolidOut {
    let p = vec4(position, 1.0);
    return SolidOut(view.raster * p, colour, normal, view.unjittered * p, view.previous * p);
}

struct SolidTargets {
    @location(0) colour: vec4<f32>,
    @location(1) motion: vec4<f32>,
}

// A fixed light from high on one side, and an ambient floor so no face goes black.
const SOLID_LIGHT: vec3<f32> = vec3(0.35, 0.85, 0.4);

@fragment fn solid_fragment(input: SolidOut) -> SolidTargets {
    let lit = 0.25 + 0.75 * max(dot(normalize(input.normal), normalize(SOLID_LIGHT)), 0.0);
    // Screen motion of a still solid under the moving camera, previous minus current, in pixels.
    var motion = vec2(65504.0);
    if input.current.w > 0.0 && input.previous.w > 0.0 {
        motion = (input.previous.xy / input.previous.w - input.current.xy / input.current.w)
            * vec2(0.5, -0.5) * aux.extent.xy;
    }
    return SolidTargets(shade(vec4(input.colour.rgb * lit, 1.0)), vec4(motion, 0.0, 0.0));
}
