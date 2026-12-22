
fn river_ownership_point(world: vec2<f32>, rest: vec2<f32>, transformed: bool) -> vec2<f32> {
    return select(world, rest, transformed);
}

// From below, a grazing ray can travel metres along the river for a few
// centimetres of rise. Limit the trial height to a step that stays within
// one mesh spacing of the underside seen by this pixel.
fn river_trial_in_bounds(height: f32, limit: f32, below: bool, shift: vec2<f32>, spacing: f32) -> bool {
    return abs(height) <= max(0.25, limit) && (!below || dot(shift, shift) <= spacing * spacing);
}

fn river_sheet_height(
    point: vec2<f32>, spacing: f32, row: SurfaceRow, raster: f32, datum: f32,
    transformed: bool, weight: f32,
) -> f32 {
    if weight == 0.0 { return raster; }
    var physical = raster + (row.level - datum);
    if !transformed {
        // The near plane clips triangles before any pixel can move an
        // intersection. Use exactly the raster edge there, and bring the
        // column correction back over the first half cell. The lens cut
        // calls this same function.
        var fade = 1.0;
        if RIVER_LENS && map.bodies[row.body].layers.x == 2u {
            let plane = river_near_plane();
            let clearance = dot(plane, vec4(point.x, raster, point.y, 1.0));
            fade = smoothstep(0.0, 0.5 * spacing, clearance);
            if fade == 0.0 { return raster; }
        }
        physical = mix(raster, river_column_level(point, spacing, row), fade);
    }
    return mix(raster, physical, weight);
}

@fragment fn river_fragment(input: VertexOut) -> RiverOutput {
    // Derivatives describe the rasterized triangle's map back to rest space.
    let x = dpdx(input.world);
    let y = dpdy(input.world);
    let rest_x = dpdx(input.rest);
    let rest_y = dpdy(input.rest);
    let transformed = input.surf_weight > 0.0;
    let mesh_level = input.river.x;
    let retained = input.world.y - mesh_level;
    let retained_gradient = vec2(dpdx(retained), dpdy(retained));
    let mesh_gradient = vec2(x.y, y.y);
    let mesh_det = cross2(x.xz, y.xz);
    var work: RiverTrial;
    var surface = input;
    var depth = input.clip.z;
    let spacing = input.river.y;
    let weight = river_refinement(input.world.xz, surface_body(input.body), spacing);
    // A displaced receiving sheet can overlap a river even outside the
    // narrow join correction. Plain sheets take ownership at the world hit.
    var row = surface_pixel(river_ownership_point(input.world.xz, input.rest, transformed), input.body);
    let ndc = fma(input.clip.xy * view_aux.viewport_inv_viewport.zw, vec2(2.0, -2.0), vec2(-1.0, 1.0));
    let m = view.view_proj;
    let a = fma(-ndc, vec2(m[0].w), m[0].xy);
    let b = fma(-ndc, vec2(m[2].w), m[2].xy);
    let det = cross2(a, b);
    // A negative mode is reserved for the paired raster-only inspection.
    if water.long_covariance[1].w >= 0. && weight > 0.0 && row.owned && abs(det) > 0.001 && abs(mesh_det) > 1e-12 {
        // At a fixed height, the pixel's clip x/w and y/w are two linear
        // constraints on world x/z. Work in offsets from the mesh hit.
        work.reason = 6u; // Reaching the iteration cap without another exit.
        let clip = river_clip(input.world);
        let error = fma(-ndc, vec2(clip.w), clip.xy);
        let origin = solve_horizontal(a, b, -error, det);
        let vertical = fma(-ndc, vec2(m[1].w), m[1].xy);
        let direction = solve_horizontal(a, b, -vertical, det);
        let below = river_submerged(vec2<i32>(input.clip.xy));
        var height = 0.0;
        var previous_height = 0.0;
        var previous_residual = 0.0;
        var best_error = 1e30;
        var best_step = 0u;
        var bracketed = false;
        var opposite_height = 0.0;
        var opposite_residual = 0.0;
