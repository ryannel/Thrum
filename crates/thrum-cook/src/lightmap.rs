//! Lightmap layout: an explicit step outside the ordinary cook.
//!
//! [`request_layout`] gives every instance of a scene its own charts in one or more padded
//! atlases, at the scene's density, and stores the result as a product of its own. Only an
//! explicit layout or bake request calls it: [`crate::Cooker`], the watcher and the dev server
//! never do, and nothing in the source tree is a layout input. A mesh's material coordinates are
//! never rewritten; the layout gives each triangle corner of the cooked mesh a second coordinate.
//!
//! Charts are connected triangles within five degrees of their first triangle's plane, projected
//! onto that plane, so a chart keeps world area to within half a percent. Each chart is turned to
//! its smallest bounding rectangle, given at least 2 × 2 interior texels, and padded so that its
//! own mip chain never filters from a neighbour: see [`mip_chain`].
//!
//! The product is keyed, under the same rule as the ordinary cook's actions, by every
//! participating instance's identity, mesh content address and world transform, and by the
//! settings. Its cache lives in the store's `lightmap-layout` folder, which the ordinary cook
//! never reads.

#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "mesh indices, chart counts and clamped atlas texel coordinates fit in u32/i64"
)]

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::{Path, PathBuf};

use glam::{DMat4, DVec2, DVec3};
use thrum_asset::layout::CONTAINER_FORMAT;
use thrum_asset::lightmap_layout::{
    Atlas, Chart, Instance, LayoutMeta, LightmapLayout, MAGIC, TexelRect, tag,
};
use thrum_asset::{AssetStore, ContentHash, MeshProduct};

use crate::{Cas, CookError, write::ContainerWriter};

/// Bump when the layout's bytes for the same inputs change.
const RECIPE: &str = "lightmap layout recipe 1";
/// Folder of the store that maps layout keys to layout products.
const CACHE: &str = "lightmap-layout";
/// Neighbouring triangles join a chart while within five degrees of its first triangle's plane.
const COPLANAR: f64 = 0.996_194_698_091_745_5;
const NONE: u32 = u32::MAX;

/// How the layout shares out texels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutSettings {
    /// The scene's density: texels per metre of world surface along each axis.
    pub texels_per_unit: f32,
    /// The device's largest texture width or height, a power of two.
    pub atlas_limit: u32,
    /// The longest mip chain a chart may declare, level 0 included.
    pub max_levels: u32,
    /// The fewest padding texels around a chart at level 0.
    pub padding: u32,
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self {
            texels_per_unit: 8.,
            atlas_limit: 4096,
            max_levels: 4,
            padding: 1,
        }
    }
}

/// One participating instance.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutInstance {
    /// Persistent identity, unique within the request.
    pub id: String,
    /// Content address of its cooked mesh in the store.
    pub mesh: ContentHash,
    /// World transform, column-major.
    pub transform: [f64; 16],
}

/// An explicit request for a scene's lightmap layout.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutRequest {
    /// Density, atlas limit, mip chain and padding.
    pub settings: LayoutSettings,
    /// Instances in any order; the layout lists them by identity.
    pub instances: Vec<LayoutInstance>,
}

/// What a request produced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutReport {
    /// The layout key the product is cached under.
    pub key: ContentHash,
    /// Content address of the layout product; open it with [`LightmapLayout::open`].
    pub product: ContentHash,
    /// Whether the product came from the layout cache.
    pub reused: bool,
}

/// One level of a filtered atlas.
#[derive(Clone, Debug, PartialEq)]
pub struct MipLevel {
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
    /// `width × height × channels` values, row by row.
    pub values: Vec<f32>,
}

/// The folder of a store that holds the layout cache.
pub fn cache_folder(store_root: &Path) -> PathBuf {
    store_root.join(CACHE)
}

fn refuse(reason: impl std::fmt::Display) -> CookError {
    CookError::Source(format!("lightmap layout: {reason}"))
}

fn canonical(request: &LayoutRequest) -> Result<Vec<&LayoutInstance>, CookError> {
    let s = request.settings;
    if !(s.texels_per_unit.is_finite() && s.texels_per_unit > 0.) {
        return Err(refuse("texels per unit must be positive"));
    }
    if !(1..=8).contains(&s.max_levels) || !(1..=64).contains(&s.padding) {
        return Err(refuse("mip levels must be 1 to 8 and padding 1 to 64"));
    }
    if !s.atlas_limit.is_power_of_two() || s.atlas_limit < 8 << s.max_levels {
        return Err(refuse(format!(
            "atlas limit {} must be a power of two of at least {}",
            s.atlas_limit,
            8 << s.max_levels
        )));
    }
    let mut instances: Vec<_> = request.instances.iter().collect();
    instances.sort_by(|a, b| a.id.cmp(&b.id));
    if instances.is_empty() {
        return Err(refuse("no instances"));
    }
    for pair in instances.windows(2) {
        if pair[0].id == pair[1].id {
            return Err(refuse(format!("instance `{}` appears twice", pair[0].id)));
        }
    }
    for instance in &instances {
        let matrix = DMat4::from_cols_array(&instance.transform);
        if instance.id.is_empty()
            || !instance.transform.iter().all(|v| v.is_finite())
            || matrix.determinant().abs() < 1e-12
        {
            return Err(refuse(format!(
                "instance `{}` needs an identity and an invertible finite transform",
                instance.id
            )));
        }
    }
    Ok(instances)
}

/// The key a request's product is cached under: the recipe, the settings, and each instance's
/// identity, mesh content address and world transform.
///
/// # Errors
/// Refuses invalid settings, duplicate or empty identities and singular transforms.
pub fn layout_key(request: &LayoutRequest) -> Result<ContentHash, CookError> {
    let instances = canonical(request)?;
    let s = request.settings;
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"thrum-cook lightmap layout\0");
    hasher.update(env!("THRUM_COOK_LIBRARIES").as_bytes());
    hasher.update(b"\0");
    hasher.update(RECIPE.as_bytes());
    hasher.update(b"\0");
    hasher.update(&CONTAINER_FORMAT.to_le_bytes());
    hasher.update(&s.texels_per_unit.to_bits().to_le_bytes());
    hasher.update(&s.atlas_limit.to_le_bytes());
    hasher.update(&s.max_levels.to_le_bytes());
    hasher.update(&s.padding.to_le_bytes());
    hasher.update(&(instances.len() as u64).to_le_bytes());
    for instance in instances {
        hasher.update(&(instance.id.len() as u64).to_le_bytes());
        hasher.update(instance.id.as_bytes());
        hasher.update(instance.mesh.as_bytes());
        for value in instance.transform {
            let bits = if value == 0. {
                0_f64.to_bits()
            } else {
                value.to_bits()
            };
            hasher.update(&bits.to_le_bytes());
        }
    }
    Ok(ContentHash::from_bytes(*hasher.finalize().as_bytes()))
}

/// Lay out a scene, or reuse the cached layout for exactly these inputs.
///
/// The product goes into the store's content-addressed products and its key into the layout
/// cache. No manifest, action key or input scan of the ordinary cook changes.
///
/// # Errors
/// Refuses invalid requests, missing or malformed meshes, and a chart larger than the atlas
/// limit at the requested density; reports store I/O failures.
pub fn request_layout(store: &Cas, request: &LayoutRequest) -> Result<LayoutReport, CookError> {
    let key = layout_key(request)?;
    let folder = cache_folder(store.store().root());
    let record = folder.join(key.to_hex());
    if let Ok(bytes) = crate::fs::read(&record)
        && let Ok(digest) = <[u8; 32]>::try_from(bytes.as_slice())
    {
        let product = ContentHash::from_bytes(digest);
        if let Ok(bytes) = store.store().map(&product)
            && product.verify(&bytes).is_ok()
            && LightmapLayout::open(&bytes).is_ok()
        {
            return Ok(LayoutReport {
                key,
                product,
                reused: true,
            });
        }
    }
    let bytes = build(store.store(), request)?;
    LightmapLayout::open(&bytes)?;
    let product = store.put(&bytes)?;
    crate::fs::create_dir_all(&folder)?;
    let temporary = folder.join(format!(".{}.tmp", key.to_hex()));
    crate::fs::write(&temporary, product.as_bytes())?;
    crate::fs::rename(&temporary, &record)?;
    Ok(LayoutReport {
        key,
        product,
        reused: false,
    })
}

/// One chart before packing.
struct Unwrapped {
    /// Triangles of the instance's mesh, ascending.
    triangles: Vec<u32>,
    /// Level-0 texel coordinates of each triangle's corners inside the interior.
    local: Vec<[DVec2; 3]>,
    interior: [u32; 2],
    levels: u32,
    pad: u32,
    size: [u32; 2],
}

impl Unwrapped {
    fn align(&self) -> u32 {
        1 << (self.levels - 1)
    }
}

struct Laid {
    charts: Vec<Unwrapped>,
    triangles: usize,
}

fn build(store: &AssetStore, request: &LayoutRequest) -> Result<Vec<u8>, CookError> {
    let instances = canonical(request)?;
    let settings = request.settings;
    let mut meshes: HashMap<ContentHash, MeshProduct> = HashMap::new();
    let mut laid = Vec::with_capacity(instances.len());
    for instance in &instances {
        if let Entry::Vacant(entry) = meshes.entry(instance.mesh) {
            let bytes = store.map(&instance.mesh).map_err(|error| {
                refuse(format!(
                    "instance `{}`: mesh {}: {error}",
                    instance.id, instance.mesh
                ))
            })?;
            instance.mesh.verify(&bytes)?;
            let mesh = MeshProduct::open(bytes)?;
            mesh.validate_references()?;
            entry.insert(mesh);
        }
        let mesh = &meshes[&instance.mesh];
        let charts = unwrap(instance, mesh, settings)?;
        laid.push(Laid {
            charts,
            triangles: mesh.indices().len() / 3,
        });
    }
    let (placements, atlases) = pack(&laid, settings.atlas_limit);

    let mut charts = Vec::new();
    let mut table = Vec::with_capacity(instances.len());
    let mut corners = Vec::new();
    let mut triangle_charts = Vec::new();
    let mut names = String::new();
    for ((instance, laid), placed) in instances.iter().zip(&laid).zip(&placements) {
        let first = charts.len() as u32;
        let corner_start = corners.len() as u32;
        let mut instance_corners = vec![[0_f32; 2]; laid.triangles * 3];
        let mut instance_charts = vec![NONE; laid.triangles];
        for (index, (chart, &(atlas, x, y))) in laid.charts.iter().zip(placed).enumerate() {
            let global = first + index as u32;
            let dims = DVec2::new(
                f64::from(atlases[atlas as usize].width),
                f64::from(atlases[atlas as usize].height),
            );
            let origin = DVec2::new(f64::from(x + chart.pad), f64::from(y + chart.pad));
            for (&triangle, local) in chart.triangles.iter().zip(&chart.local) {
                instance_charts[triangle as usize] = global;
                for (corner, point) in local.iter().enumerate() {
                    let uv = (origin + *point) / dims;
                    instance_corners[triangle as usize * 3 + corner] =
                        [uv.x as f32, uv.y as f32].map(|v| v.clamp(0., 1.));
                }
            }
            charts.push(Chart {
                atlas,
                levels: chart.levels,
                allocation: [x, y, chart.size[0], chart.size[1]],
                interior: [
                    x + chart.pad,
                    y + chart.pad,
                    chart.interior[0],
                    chart.interior[1],
                ],
            });
        }
        corners.extend(instance_corners);
        triangle_charts.extend(instance_charts);
        names.push_str(&instance.id);
        table.push(Instance {
            mesh: *instance.mesh.as_bytes(),
            transform: instance.transform,
            id_end: names.len() as u32,
            chart_start: first,
            chart_end: charts.len() as u32,
            corner_start,
            corner_end: corners.len() as u32,
            reserved: 0,
        });
    }
    let meta = LayoutMeta {
        texels_per_unit: settings.texels_per_unit,
        atlas_limit: settings.atlas_limit,
        max_levels: settings.max_levels,
        padding: settings.padding,
    };
    Ok(ContainerWriter::new(MAGIC)
        .section(tag::META, &[meta])
        .section(tag::ATLASES, &atlases)
        .section(tag::CHARTS, &charts)
        .section(tag::INSTANCES, &table)
        .section(tag::CORNERS, &corners)
        .section(tag::TRIANGLE_CHARTS, &triangle_charts)
        .section(tag::NAMES, names.as_bytes())
        .finish())
}

fn unwrap(
    instance: &LayoutInstance,
    mesh: &MeshProduct,
    settings: LayoutSettings,
) -> Result<Vec<Unwrapped>, CookError> {
    let matrix = DMat4::from_cols_array(&instance.transform);
    let positions = mesh.positions();
    let indices = mesh.indices();
    let world: Vec<DVec3> = positions
        .iter()
        .map(|p| matrix.transform_point3(DVec3::from(p.map(f64::from))))
        .collect();
    // Corners at the same authored position are one point of the surface, whatever their
    // material coordinates or normals.
    let mut weld: HashMap<[u32; 3], u32> = HashMap::new();
    let welded: Vec<u32> = positions
        .iter()
        .map(|p| {
            let key = p.map(|v| {
                if v == 0. {
                    0_f32.to_bits()
                } else {
                    v.to_bits()
                }
            });
            let next = weld.len() as u32;
            *weld.entry(key).or_insert(next)
        })
        .collect();
    let triangles = indices.len() / 3;
    let corner = |t: usize, k: usize| indices[t * 3 + k] as usize;
    let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
    for p in &world {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let scale = (hi - lo).length().max(f64::MIN_POSITIVE);
    let mut normals = Vec::with_capacity(triangles);
    let mut areas = Vec::with_capacity(triangles);
    for t in 0..triangles {
        let [a, b, c] = [0, 1, 2].map(|k| world[corner(t, k)]);
        let cross = (b - a).cross(c - a);
        let area = cross.length() * 0.5;
        let degenerate = area <= (scale * 1e-7).powi(2);
        areas.push(if degenerate { 0. } else { area });
        normals.push(if degenerate {
            DVec3::ZERO
        } else {
            cross / (2. * area)
        });
    }
    let mut edges: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for t in 0..triangles {
        for k in 0..3 {
            let (a, b) = (welded[corner(t, k)], welded[corner(t, (k + 1) % 3)]);
            if a != b {
                edges
                    .entry((a.min(b), a.max(b)))
                    .or_default()
                    .push(t as u32);
            }
        }
    }
    let edges_ref = &edges;
    let welded_ref = &welded;
    let neighbours = move |t: usize| {
        (0..3).flat_map(move |k| {
            let (a, b) = (welded_ref[corner(t, k)], welded_ref[corner(t, (k + 1) % 3)]);
            edges_ref
                .get(&(a.min(b), a.max(b)))
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .copied()
                .filter(move |&q| q as usize != t)
        })
    };
    let solid: Vec<f64> = areas.iter().copied().filter(|a| *a > 0.).collect();
    let cell = if solid.is_empty() {
        1.
    } else {
        2. * (solid.iter().sum::<f64>() / solid.len() as f64).sqrt()
    };
    let tolerance = scale * 1e-9;

    let mut chart_of = vec![NONE; triangles];
    let mut planes: Vec<(DVec3, DVec3)> = Vec::new();
    for seed in 0..triangles {
        if chart_of[seed] != NONE || areas[seed] == 0. {
            continue;
        }
        let id = planes.len() as u32;
        let normal = normals[seed];
        let u = normal.any_orthonormal_vector();
        let v = normal.cross(u);
        planes.push((u, v));
        let project = |t: usize| {
            [0, 1, 2].map(|k| DVec2::new(world[corner(t, k)].dot(u), world[corner(t, k)].dot(v)))
        };
        let mut grid = Grid::new(cell);
        chart_of[seed] = id;
        let first = project(seed);
        grid.insert(0, &first);
        let mut flat = vec![first];
        let mut members = vec![seed as u32];
        let mut cursor = 0;
        while cursor < members.len() {
            let t = members[cursor] as usize;
            cursor += 1;
            for q in neighbours(t) {
                let q = q as usize;
                if chart_of[q] != NONE || areas[q] == 0. || normals[q].dot(normal) < COPLANAR {
                    continue;
                }
                let shape = project(q);
                if grid
                    .near(&shape)
                    .any(|other| overlaps(&shape, &flat[other], tolerance))
                {
                    continue;
                }
                chart_of[q] = id;
                grid.insert(flat.len() as u32, &shape);
                flat.push(shape);
                members.push(q as u32);
            }
        }
    }
    // Degenerate triangles cover no area; they join a neighbouring chart, or stand alone.
    loop {
        let mut changed = false;
        for t in 0..triangles {
            if chart_of[t] == NONE
                && let Some(chart) = neighbours(t)
                    .map(|q| chart_of[q as usize])
                    .find(|c| *c != NONE)
            {
                chart_of[t] = chart;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for slot in &mut chart_of {
        if *slot == NONE {
            *slot = planes.len() as u32;
            planes.push((DVec3::X, DVec3::Z));
        }
    }
    let mut members = vec![Vec::new(); planes.len()];
    for (t, chart) in chart_of.iter().enumerate() {
        members[*chart as usize].push(t as u32);
    }
    members
        .into_iter()
        .zip(planes)
        .map(|(triangles, plane)| {
            unwrap_chart(instance, &world, indices, triangles, plane, settings)
        })
        .collect()
}

fn unwrap_chart(
    instance: &LayoutInstance,
    world: &[DVec3],
    indices: &[u32],
    triangles: Vec<u32>,
    (u, v): (DVec3, DVec3),
    settings: LayoutSettings,
) -> Result<Unwrapped, CookError> {
    let density = f64::from(settings.texels_per_unit);
    let limit = settings.atlas_limit;
    let flat: Vec<[DVec2; 3]> = triangles
        .iter()
        .map(|&t| {
            [0, 1, 2].map(|k| {
                let p = world[indices[t as usize * 3 + k] as usize];
                DVec2::new(p.dot(u), p.dot(v))
            })
        })
        .collect();
    let (axis, extent) = smallest_rectangle(&flat);
    let side = |x: f64| {
        if x > f64::from(limit) {
            None
        } else {
            Some(((x - 1e-3).ceil().max(2.)) as u32)
        }
    };
    let extent = extent * density;
    let (Some(iw), Some(ih)) = (side(extent.x), side(extent.y)) else {
        return Err(chart_too_large(instance, extent, settings));
    };
    let offset = (DVec2::new(f64::from(iw), f64::from(ih)) - extent) * 0.5;
    let perpendicular = DVec2::new(-axis.y, axis.x);
    let mut lo = DVec2::splat(f64::MAX);
    for p in flat.iter().flatten() {
        lo = lo.min(DVec2::new(p.dot(axis), p.dot(perpendicular)));
    }
    let interior = DVec2::new(f64::from(iw), f64::from(ih));
    let local = flat
        .iter()
        .map(|corners| {
            corners.map(|p| {
                let turned = DVec2::new(p.dot(axis), p.dot(perpendicular)) - lo;
                (turned * density + offset).clamp(DVec2::ZERO, interior)
            })
        })
        .collect();
    let shortest = iw.min(ih);
    let mut reductions = 0;
    while reductions + 1 < settings.max_levels && shortest >= 4 << (reductions + 1) {
        reductions += 1;
    }
    let align = 1 << reductions;
    let pad = settings.padding.max(align);
    let size = [
        (iw + 2 * pad).next_multiple_of(align),
        (ih + 2 * pad).next_multiple_of(align),
    ];
    if size[0] > limit || size[1] > limit {
        return Err(chart_too_large(instance, extent, settings));
    }
    Ok(Unwrapped {
        triangles,
        local,
        interior: [iw, ih],
        levels: reductions + 1,
        pad,
        size,
    })
}

fn chart_too_large(
    instance: &LayoutInstance,
    extent: DVec2,
    settings: LayoutSettings,
) -> CookError {
    refuse(format!(
        "instance `{}` has a chart of {:.0} × {:.0} texels at {} texels per unit, beyond the atlas \
         limit {} with its padding; lower the density or split the surface",
        instance.id, extent.x, extent.y, settings.texels_per_unit, settings.atlas_limit
    ))
}

/// The direction of the smallest-area bounding rectangle of the points, with its extent along
/// that direction and its perpendicular, the longer side first.
fn smallest_rectangle(triangles: &[[DVec2; 3]]) -> (DVec2, DVec2) {
    let mut points: Vec<DVec2> = triangles.iter().flatten().copied().collect();
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup();
    let hull = convex_hull(&points);
    let mut best = (DVec2::X, DVec2::ZERO, f64::MAX);
    let mut consider = |axis: DVec2| {
        let perpendicular = DVec2::new(-axis.y, axis.x);
        let (mut lo, mut hi) = (DVec2::splat(f64::MAX), DVec2::splat(f64::MIN));
        for p in &hull {
            let q = DVec2::new(p.dot(axis), p.dot(perpendicular));
            lo = lo.min(q);
            hi = hi.max(q);
        }
        let extent = hi - lo;
        let area = extent.x * extent.y;
        if area < best.2 * (1. - 1e-9) {
            best = (axis, extent, area);
        }
    };
    consider(DVec2::X);
    for (index, a) in hull.iter().enumerate() {
        let edge = hull[(index + 1) % hull.len()] - *a;
        if edge.length_squared() > 0. {
            consider(edge.normalize());
        }
    }
    let (axis, extent, _) = best;
    if extent.y > extent.x {
        (DVec2::new(-axis.y, axis.x), DVec2::new(extent.y, extent.x))
    } else {
        (axis, extent)
    }
}

/// Andrew's monotone chain over points sorted by x then y.
fn convex_hull(points: &[DVec2]) -> Vec<DVec2> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let turn = |o: DVec2, a: DVec2, b: DVec2| (a - o).perp_dot(b - o);
    let mut hull: Vec<DVec2> = Vec::with_capacity(points.len() * 2);
    for pass in [false, true] {
        let start = hull.len();
        let ordered: Box<dyn Iterator<Item = &DVec2>> = if pass {
            Box::new(points.iter().rev())
        } else {
            Box::new(points.iter())
        };
        for &p in ordered {
            while hull.len() >= start + 2
                && turn(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    hull
}

/// Whether two triangles share interior area, by separating axes; touching is not overlap.
fn overlaps(a: &[DVec2; 3], b: &[DVec2; 3], tolerance: f64) -> bool {
    for shape in [a, b] {
        for k in 0..3 {
            let edge = shape[(k + 1) % 3] - shape[k];
            let axis = DVec2::new(-edge.y, edge.x);
            if axis.length_squared() == 0. {
                continue;
            }
            let axis = axis.normalize();
            let range = |s: &[DVec2; 3]| {
                s.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
                    let d = p.dot(axis);
                    (lo.min(d), hi.max(d))
                })
            };
            let (alo, ahi) = range(a);
            let (blo, bhi) = range(b);
            if ahi <= blo + tolerance || bhi <= alo + tolerance {
                return false;
            }
        }
    }
    true
}

/// A uniform grid over a chart's projected triangles, for overlap queries.
struct Grid {
    cell: f64,
    cells: HashMap<(i64, i64), Vec<u32>>,
    /// Triangles too large to file by cell, tested against every query.
    large: Vec<u32>,
}

impl Grid {
    const MOST_CELLS: i64 = 256;

    fn new(cell: f64) -> Self {
        Self {
            cell,
            cells: HashMap::new(),
            large: Vec::new(),
        }
    }

    fn span(&self, shape: &[DVec2; 3]) -> [i64; 4] {
        let lo = shape[0].min(shape[1]).min(shape[2]) / self.cell;
        let hi = shape[0].max(shape[1]).max(shape[2]) / self.cell;
        [lo.x, lo.y, hi.x, hi.y].map(|v| v.floor() as i64)
    }

    fn insert(&mut self, index: u32, shape: &[DVec2; 3]) {
        let [x0, y0, x1, y1] = self.span(shape);
        if (x1 - x0 + 1) * (y1 - y0 + 1) > Self::MOST_CELLS {
            self.large.push(index);
            return;
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                self.cells.entry((x, y)).or_default().push(index);
            }
        }
    }

    fn near(&self, shape: &[DVec2; 3]) -> impl Iterator<Item = usize> + '_ {
        let [x0, y0, x1, y1] = self.span(shape);
        let filed: Vec<u32> = if (x1 - x0 + 1) * (y1 - y0 + 1) > Self::MOST_CELLS {
            self.cells.values().flatten().copied().collect()
        } else {
            (x0..=x1)
                .flat_map(|x| (y0..=y1).map(move |y| (x, y)))
                .filter_map(|key| self.cells.get(&key))
                .flatten()
                .copied()
                .collect()
        };
        filed
            .into_iter()
            .chain(self.large.iter().copied())
            .map(|index| index as usize)
    }
}

type Placement = (u32, u32, u32);

/// Place every chart: an instance's charts shelf-packed into blocks, then blocks shelf-packed
/// into atlases. Returns, per instance and chart, `(atlas, x, y)` of its allocation, and the
/// atlases, each the smallest power of two holding what it was given.
fn pack(laid: &[Laid], limit: u32) -> (Vec<Vec<Placement>>, Vec<Atlas>) {
    struct Block {
        instance: usize,
        size: [u32; 2],
        charts: Vec<(usize, u32, u32)>,
    }
    let grain = laid
        .iter()
        .flat_map(|l| &l.charts)
        .map(Unwrapped::align)
        .max()
        .unwrap_or(1);
    let mut blocks = Vec::new();
    for (instance, laid) in laid.iter().enumerate() {
        let mut order: Vec<usize> = (0..laid.charts.len()).collect();
        order.sort_by_key(|&c| {
            let size = laid.charts[c].size;
            (std::cmp::Reverse(size[1]), std::cmp::Reverse(size[0]), c)
        });
        let area: u64 = laid
            .charts
            .iter()
            .map(|c| u64::from(c.size[0]) * u64::from(c.size[1]))
            .sum();
        let widest = laid.charts.iter().map(|c| c.size[0]).max().unwrap_or(0);
        let width = widest
            .max((area as f64).sqrt().ceil() as u32)
            .next_multiple_of(grain)
            .min(limit);
        let mut block = Block {
            instance,
            size: [0, 0],
            charts: Vec::new(),
        };
        let (mut x, mut y, mut shelf) = (0_u32, 0_u32, 0_u32);
        for c in order {
            let chart = &laid.charts[c];
            let [w, h] = chart.size;
            let mut px = x.next_multiple_of(chart.align());
            if px + w > width {
                y = (y + shelf).next_multiple_of(grain);
                (px, shelf) = (0, 0);
            }
            if y + h > limit {
                block.size = [block.size[0], y].map(|v| v.next_multiple_of(grain));
                blocks.push(std::mem::replace(
                    &mut block,
                    Block {
                        instance,
                        size: [0, 0],
                        charts: Vec::new(),
                    },
                ));
                (px, y, shelf) = (0, 0, 0);
            }
            block.charts.push((c, px, y));
            x = px + w;
            shelf = shelf.max(h);
            block.size[0] = block.size[0].max(x);
        }
        block.size = [block.size[0], y + shelf].map(|v| v.next_multiple_of(grain).max(grain));
        blocks.push(block);
    }
    let mut order: Vec<usize> = (0..blocks.len()).collect();
    order.sort_by_key(|&b| {
        let size = blocks[b].size;
        (std::cmp::Reverse(size[1]), std::cmp::Reverse(size[0]), b)
    });
    let mut placements: Vec<Vec<(u32, u32, u32)>> = laid
        .iter()
        .map(|l| vec![(0, 0, 0); l.charts.len()])
        .collect();
    let mut used: Vec<[u32; 2]> = vec![[0, 0]];
    let (mut x, mut y, mut shelf) = (0, 0, 0);
    for b in order {
        let block = &blocks[b];
        let [w, h] = block.size;
        if x + w > limit {
            (x, y, shelf) = (0, y + shelf, 0);
        }
        if y + h > limit {
            used.push([0, 0]);
            (x, y, shelf) = (0, 0, 0);
        }
        let atlas = used.len() - 1;
        for &(c, cx, cy) in &block.charts {
            placements[block.instance][c] = (atlas as u32, x + cx, y + cy);
        }
        x += w;
        shelf = shelf.max(h);
        used[atlas] = [used[atlas][0].max(x), used[atlas][1].max(y + shelf)];
    }
    let mut atlases: Vec<Atlas> = used
        .into_iter()
        .map(|[w, h]| Atlas {
            width: w.next_power_of_two().max(grain),
            height: h.next_power_of_two().max(grain),
            levels: 1,
            reserved: 0,
        })
        .collect();
    for (laid, placed) in laid.iter().zip(&placements) {
        for (chart, &(atlas, _, _)) in laid.charts.iter().zip(placed) {
            let atlas = &mut atlases[atlas as usize];
            atlas.levels = atlas.levels.max(chart.levels);
        }
    }
    (placements, atlases)
}

/// Whether the texel square `[x, x + 1] × [y, y + 1]` and a triangle share interior area.
fn texel_overlaps(x: f64, y: f64, triangle: &[DVec2; 3]) -> bool {
    const EPSILON: f64 = 1e-6;
    let (lo, hi) = (
        triangle[0].min(triangle[1]).min(triangle[2]),
        triangle[0].max(triangle[1]).max(triangle[2]),
    );
    if hi.x <= x + EPSILON
        || lo.x >= x + 1. - EPSILON
        || hi.y <= y + EPSILON
        || lo.y >= y + 1. - EPSILON
    {
        return false;
    }
    let square = [
        DVec2::new(x, y),
        DVec2::new(x + 1., y),
        DVec2::new(x + 1., y + 1.),
        DVec2::new(x, y + 1.),
    ];
    for k in 0..3 {
        let edge = triangle[(k + 1) % 3] - triangle[k];
        let axis = DVec2::new(-edge.y, edge.x);
        if axis.length_squared() == 0. {
            return false;
        }
        let axis = axis.normalize();
        let (tlo, thi) = triangle.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
            (lo.min(p.dot(axis)), hi.max(p.dot(axis)))
        });
        let (slo, shi) = square.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
            (lo.min(p.dot(axis)), hi.max(p.dot(axis)))
        });
        if thi <= slo + EPSILON || shi <= tlo + EPSILON {
            return false;
        }
    }
    true
}

/// Each atlas texel's chart (`u32::MAX` for none) and whether a triangle of it covers the texel.
///
/// A texel is covered when any triangle of its chart shares area with the texel's square, the
/// conservative rasterisation a bake samples. Texels of the allocation that no triangle reaches
/// are padding.
///
/// # Panics
/// When `atlas` is not an atlas of the layout.
pub fn rasterise(layout: &LightmapLayout<'_>, atlas: usize) -> (Vec<u32>, Vec<bool>) {
    let Atlas { width, height, .. } = layout.atlases()[atlas];
    let (w, h) = (width as usize, height as usize);
    let mut owner = vec![NONE; w * h];
    for (index, chart) in layout.charts().iter().enumerate() {
        if chart.atlas as usize != atlas {
            continue;
        }
        let [x, y, cw, ch] = chart.allocation.map(|v| v as usize);
        for row in y..y + ch {
            owner[row * w + x..row * w + x + cw].fill(index as u32);
        }
    }
    let mut covered = vec![false; w * h];
    let dims = DVec2::new(f64::from(width), f64::from(height));
    for instance in layout.instances() {
        for (t, &chart) in instance.triangle_charts.iter().enumerate() {
            let rect: TexelRect = layout.charts()[chart as usize].allocation;
            if layout.charts()[chart as usize].atlas as usize != atlas {
                continue;
            }
            let triangle: [DVec2; 3] = std::array::from_fn(|k| {
                let [u, v] = instance.corners[t * 3 + k];
                DVec2::new(f64::from(u), f64::from(v)) * dims
            });
            let lo = triangle[0].min(triangle[1]).min(triangle[2]).floor();
            let hi = triangle[0].max(triangle[1]).max(triangle[2]).ceil();
            let x0 = (lo.x.max(0.) as u32).max(rect[0]);
            let y0 = (lo.y.max(0.) as u32).max(rect[1]);
            let x1 = (hi.x as u32).min(rect[0] + rect[2]);
            let y1 = (hi.y as u32).min(rect[1] + rect[3]);
            for ty in y0..y1 {
                for tx in x0..x1 {
                    if texel_overlaps(f64::from(tx), f64::from(ty), &triangle) {
                        covered[ty as usize * w + tx as usize] = true;
                    }
                }
            }
        }
    }
    (owner, covered)
}

/// Fill each padding texel from the filled texels of its own chart, ring by ring.
fn dilate(
    width: usize,
    height: usize,
    channels: usize,
    owner: &[u32],
    filled: &mut [bool],
    values: &mut [f32],
) {
    let neighbours = |index: usize| {
        let (x, y) = ((index % width).cast_signed(), (index / width).cast_signed());
        (-1..=1_isize)
            .flat_map(move |dy| (-1..=1_isize).map(move |dx| (x + dx, y + dy)))
            .filter(move |&(nx, ny)| {
                (nx, ny) != (x, y)
                    && nx >= 0
                    && ny >= 0
                    && nx.cast_unsigned() < width
                    && ny.cast_unsigned() < height
            })
            .map(move |(nx, ny)| ny.cast_unsigned() * width + nx.cast_unsigned())
    };
    let mut queued = filled.to_vec();
    let mut frontier: Vec<usize> = Vec::new();
    for index in 0..owner.len() {
        if !filled[index]
            && owner[index] != NONE
            && neighbours(index).any(|n| filled[n] && owner[n] == owner[index])
        {
            queued[index] = true;
            frontier.push(index);
        }
    }
    let mut sum = vec![0_f32; channels];
    while !frontier.is_empty() {
        let mut results = Vec::with_capacity(frontier.len() * channels);
        for &index in &frontier {
            sum.fill(0.);
            let mut count = 0_u32;
            for n in neighbours(index) {
                if filled[n] && owner[n] == owner[index] {
                    count += 1;
                    for (s, v) in sum
                        .iter_mut()
                        .zip(&values[n * channels..(n + 1) * channels])
                    {
                        *s += v;
                    }
                }
            }
            results.extend(sum.iter().map(|s| s / count as f32));
        }
        let mut next = Vec::new();
        for (slot, &index) in frontier.iter().enumerate() {
            values[index * channels..(index + 1) * channels]
                .copy_from_slice(&results[slot * channels..(slot + 1) * channels]);
            filled[index] = true;
        }
        for &index in &frontier {
            for n in neighbours(index) {
                if !queued[n] && owner[n] == owner[index] {
                    queued[n] = true;
                    next.push(n);
                }
            }
        }
        frontier = next;
    }
}

/// Filter one atlas into its declared mip levels, each chart separately.
///
/// `level0` holds `width × height × channels` values; only texels its charts cover are read. At
/// every level a chart's covered texels average its own covered texels of the level above, and
/// its padding is extended from its own edge values. A chart's allocation is aligned to its
/// chain, so no texel of a declared level filters from another chart. Past a chart's chain, its
/// texels are a plain average and no longer belong to it. Texels of no chart are zero.
///
/// # Errors
/// Refuses a missing atlas, no channels or a level 0 of the wrong length.
pub fn mip_chain(
    layout: &LightmapLayout<'_>,
    atlas: usize,
    channels: usize,
    level0: &[f32],
) -> Result<Vec<MipLevel>, CookError> {
    let Some(&Atlas {
        width,
        height,
        levels,
        ..
    }) = layout.atlases().get(atlas)
    else {
        return Err(refuse(format!("no atlas {atlas}")));
    };
    let (w, h) = (width as usize, height as usize);
    if channels == 0 || level0.len() != w * h * channels {
        return Err(refuse(format!(
            "level 0 needs {} values for {width} × {height} texels of {channels} channels",
            w * h * channels
        )));
    }
    let (mut owner, mut covered) = rasterise(layout, atlas);
    let mut values = vec![0_f32; level0.len()];
    for (index, &is_covered) in covered.iter().enumerate().take(w * h) {
        if is_covered {
            let span = index * channels..(index + 1) * channels;
            values[span.clone()].copy_from_slice(&level0[span]);
        }
    }
    dilate(w, h, channels, &owner, &mut covered, &mut values);
    let mut chain = vec![MipLevel {
        width,
        height,
        values,
    }];
    let charts = layout.charts();
    for level in 1..levels {
        let previous = &chain[level as usize - 1];
        let (pw, nw, nh) = (
            previous.width as usize,
            (width >> level) as usize,
            (height >> level) as usize,
        );
        let mut next_owner = vec![NONE; nw * nh];
        let mut next_covered = vec![false; nw * nh];
        let mut next = vec![0_f32; nw * nh * channels];
        for y in 0..nh {
            for x in 0..nw {
                let children =
                    [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dy)| (2 * y + dy) * pw + 2 * x + dx);
                let chart = owner[children[0]];
                let own = chart != NONE
                    && children.iter().all(|&c| owner[c] == chart)
                    && charts[chart as usize].levels > level;
                let index = y * nw + x;
                let take: Vec<usize> = if own {
                    next_owner[index] = chart;
                    let kept: Vec<usize> = children.into_iter().filter(|&c| covered[c]).collect();
                    next_covered[index] = !kept.is_empty();
                    kept
                } else {
                    children.to_vec()
                };
                if !take.is_empty() && (!own || next_covered[index]) {
                    for channel in 0..channels {
                        let total: f32 = take
                            .iter()
                            .map(|&c| previous.values[c * channels + channel])
                            .sum();
                        next[index * channels + channel] = total / take.len() as f32;
                    }
                }
            }
        }
        dilate(nw, nh, channels, &next_owner, &mut next_covered, &mut next);
        owner = next_owner;
        covered = next_covered;
        chain.push(MipLevel {
            width: width >> level,
            height: height >> level,
            values: next,
        });
    }
    Ok(chain)
}
