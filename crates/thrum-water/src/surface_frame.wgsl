struct SeaFrame {
    basis:mat3x3<f32>,
    label:vec3<f32>,
}
fn sea_grid_frame(index:u32, local:vec2<f32>, spacing:f32, radius:f32)->SeaFrame {
    // Neighbours stay inside this ring's full grid. Its inner hole skips
    // indices only, so the cache also holds the nodes either side of the seam.
    let grid_radius = sea_grid_radius(spacing);
    let row = 2u*grid_radius+1u;
    let left = select(1u, 0u, local.x <= -radius);
    let right = select(1u, 0u, local.x >= radius);
    let below = select(1u, 0u, local.y <= -radius);
    let above = select(1u, 0u, local.y >= radius);
    let x0 = surf_current(index-left);
    let x1 = surf_current(index+right);
    let z0 = surf_current(index-row*below);
    let z1 = surf_current(index+row*above);
    if min(min(x0.w, x1.w), min(z0.w, z1.w)) < 0.5 { return SeaFrame(); }
    let u = x1.xyz-x0.xyz+vec3(spacing*f32(left+right), 0.0, 0.0);
    let v = z1.xyz-z0.xyz+vec3(0.0, 0.0, spacing*f32(below+above));
    let normal = cross(v, u);
    let dx=spacing*f32(left+right);
    let dz=spacing*f32(below+above);
    let basis=mat3x3(u/dx,normal/max(length(normal),1e-20),v/dz);
    var label=vec3(0.0);
    if PLUNGING_SURF {
        label=vec3(surf_drift(index),
            (surf_drift(index+right)-surf_drift(index-left))/dx,
            (surf_drift(index+row*above)-surf_drift(index-row*below))/dz);
    }
    return SeaFrame(basis,label);
}

// The fine positions already lie on the adjacent ring's edge. Match its
// tangents and normal too. A one-sided difference on the fine side of a
// folding sheet would put a sharp lighting seam across the bend.
fn sea_surf_frame(index:u32, local:vec2<f32>, vertex:vec3<f32>, edge:f32)->SeaFrame {
    if vertex.z >= 0.25 || max(abs(local.x),abs(local.y)) < edge {
        return sea_grid_frame(index, local, vertex.z, edge);
    }
    // Grids are consecutive, including the nodes inside each hole.
    let radius = sea_grid_radius(vertex.z);
    let width = 2u*radius+1u;
    let cell = vec2<u32>(local + vec2(f32(radius)));
    let base = index - cell.y*width - cell.x + width*width;
    let spacing = vertex.z*2.0;
    let outer = sea_grid_radius(spacing);
    let row = 2u*outer+1u;
    // Both inner grids move together. The quarter-metre grid stays put.
    let coarse = select(local*0.5, vertex.xy/spacing, spacing == 0.25);
    let lo = floor(coarse);
    let hi = ceil(coarse);
    let p = vec2<u32>(lo + vec2(f32(outer)));
    let a = sea_grid_frame(base + p.y*row + p.x, lo, spacing, f32(outer));
    if all(lo == hi) { return a; }
    // A midpoint must interpolate exactly as the coarse triangle does.
    let q = vec2<u32>(hi + vec2(f32(outer)));
    let b = sea_grid_frame(base + q.y*row + q.x, hi, spacing, f32(outer));
    return SeaFrame((a.basis + b.basis)*0.5, (a.label + b.label)*0.5);
}
