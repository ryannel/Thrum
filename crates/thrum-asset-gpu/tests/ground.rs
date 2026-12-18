//! The drawn ground on a cooked four-tile fold: the cooked draw's ground selection, a footprint
//! reader and the tile draw caller agree with an independent scan of the decoded selected draw
//! triangles, and resident pages keep generations apart through admission, replacement,
//! eviction, slot reuse and return.
//!
//! This binary runs apart from `it` because it installs its own counting global allocator.
#![expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    reason = "the fixture's grid, tile and face counts are small non-negative integers"
)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use glam::{Mat4, Vec3};
use thrum_asset::{AssetStore, MeshProduct, Profile};
use thrum_asset_gpu::MeshLod;
use thrum_asset_gpu::ground::{
    AdmitOutcome, Footprint, GroundHistory, GroundLayout, GroundPages, GroundReader,
    GroundSelection, GroundSelector, Located, MissingPage, PageVariant, Stitch, Visits, side,
};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};
use thrum_render::contribution::{ContributionFrame, EffectTime, SunLayers};
use thrum_test_support::{CountingAllocator, Scratch, allocations::count};

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// Fine cells per tile side; a coarse cell spans two.
const TILE: i32 = 4;
/// Metres per fine cell, the two-metre square of the WP1 diagonal example.
const STEP: f32 = 2.0;
/// Tiles per valley side.
const TILES: i32 = 2;
const PIXEL_ERROR: f32 = 250.0;

/// Fine heights of the source grid. Corner 11 of the first cell is one metre high (the fold and
/// the raised interior vertex a coarse level drops), a seam vertex and an outer-edge vertex sit
/// off the coarse edge, and the corner where four tiles meet is raised.
fn height(i: i32, j: i32, edited: bool) -> f32 {
    match (i, j) {
        (1, 1) => 1.0,
        (4, 1) => 0.6,
        (4, 4) => 0.25,
        (8, 3) => 0.35,
        (6, 2) if edited => 0.9,
        (5, 3) if edited => -0.4,
        (6, 2) => 0.3,
        (2, 6) => 0.2,
        (5, 5) => 0.4,
        _ => 0.0,
    }
}

/// The independent gameplay sample: the fine source triangles with SIM-3D's 00–11 diagonal.
fn fine_height(x: f32, z: f32) -> Option<f32> {
    let n = TILE * TILES;
    let (u, v) = (x / STEP, z / STEP);
    if !(0.0..=n as f32).contains(&u) || !(0.0..=n as f32).contains(&v) {
        return None;
    }
    let (i, j) = ((u.floor() as i32).min(n - 1), (v.floor() as i32).min(n - 1));
    let (fx, fz) = (u - i as f32, v - j as f32);
    let h = |di, dj| height(i + di, j + dj, false);
    Some(if fz >= fx {
        h(0, 0) + fz * (h(0, 1) - h(0, 0)) + fx * (h(1, 1) - h(0, 1))
    } else {
        h(0, 0) + fx * (h(1, 0) - h(0, 0)) + fz * (h(1, 1) - h(1, 0))
    })
}

type Cell = (i32, i32);

/// The faces of one tile level in local fine-grid coordinates. A coarse cell on a side whose edge
/// is fine replaces that edge with the full fine sample chain and fans it to the diagonal's
/// midpoint, as WP1's generator does.
fn faces(stride: i32, fine_sides: [bool; 4]) -> Vec<[Cell; 3]> {
    let border = |p: Cell, q: Cell| -> Option<usize> {
        if p.0 == q.0 && p.0 == 0 {
            Some(side::WEST)
        } else if p.0 == q.0 && p.0 == TILE {
            Some(side::EAST)
        } else if p.1 == q.1 && p.1 == 0 {
            Some(side::SOUTH)
        } else if p.1 == q.1 && p.1 == TILE {
            Some(side::NORTH)
        } else {
            None
        }
    };
    let mut out = Vec::new();
    for z in (0..TILE).step_by(stride as usize) {
        for x in (0..TILE).step_by(stride as usize) {
            let (a, b, c, d) = (
                (x, z),
                (x, z + stride),
                (x + stride, z + stride),
                (x + stride, z),
            );
            let fine = |p: Cell, q: Cell| border(p, q).is_some_and(|s| fine_sides[s]);
            let subdivided = stride > 1
                && [(a, b), (b, c), (c, d), (d, a)]
                    .iter()
                    .any(|&(p, q)| fine(p, q));
            for tri in [[a, b, c], [a, c, d]] {
                if !subdivided {
                    out.push(tri);
                    continue;
                }
                let mid = (a.0.midpoint(c.0), a.1.midpoint(c.1));
                for k in 0..3 {
                    let (u, v) = (tri[k], tri[(k + 1) % 3]);
                    if (u == a && v == c) || (u == c && v == a) {
                        continue;
                    }
                    let count = if fine(u, v) { stride } else { 1 };
                    let chain: Vec<Cell> = (0..=count)
                        .map(|t| (u.0 + (v.0 - u.0) * t / count, u.1 + (v.1 - u.1) * t / count))
                        .collect();
                    for pair in chain.windows(2) {
                        out.push([pair[0], pair[1], mid]);
                    }
                }
            }
        }
    }
    out
}

fn write_gltf(directory: &Path, name: &str, col: i32, row: i32, tris: &[[Cell; 3]], edited: bool) {
    let mut vertices: Vec<Cell> = tris.iter().flatten().copied().collect();
    vertices.sort_unstable();
    vertices.dedup();
    let positions: Vec<[f32; 3]> = vertices
        .iter()
        .map(|&(i, j)| {
            let y = height(col * TILE + i, row * TILE + j, edited);
            [i as f32 * STEP, y, j as f32 * STEP]
        })
        .collect();
    let uvs: Vec<[f32; 2]> = vertices
        .iter()
        .map(|&(i, j)| [i as f32 / TILE as f32, j as f32 / TILE as f32])
        .collect();
    let lookup: BTreeMap<Cell, u32> = vertices
        .iter()
        .enumerate()
        .map(|(n, &v)| (v, n as u32))
        .collect();
    // Counter-clockwise from +Y.
    let indices: Vec<u32> = tris
        .iter()
        .flat_map(|tri| [tri[0], tri[2], tri[1]].map(|v| lookup[&v]))
        .collect();
    let mut bin = Vec::new();
    bin.extend_from_slice(bytemuck::cast_slice(&positions));
    let uv_offset = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(&uvs));
    let index_offset = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(&indices));
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in &positions {
        for axis in 0..3 {
            min[axis] = min[axis].min(p[axis]);
            max[axis] = max[axis].max(p[axis]);
        }
    }
    let mut json = String::new();
    write!(
        json,
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":2}}]}}],
"buffers":[{{"uri":"{name}.bin","byteLength":{len}}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":{uv_offset}}},{{"buffer":0,"byteOffset":{uv_offset},"byteLength":{uv_len}}},{{"buffer":0,"byteOffset":{index_offset},"byteLength":{index_len}}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":{count},"type":"VEC3","min":{min:?},"max":{max:?}}},
{{"bufferView":1,"componentType":5126,"count":{count},"type":"VEC2"}},{{"bufferView":2,"componentType":5125,"count":{index_count},"type":"SCALAR"}}]}}"#,
        len = bin.len(),
        uv_len = index_offset - uv_offset,
        index_len = bin.len() - index_offset,
        count = positions.len(),
        index_count = indices.len(),
    )
    .expect("json");
    std::fs::write(directory.join(format!("{name}.bin")), bin).expect("bin");
    std::fs::write(directory.join(format!("{name}.gltf")), json).expect("gltf");
}

/// One cooked placement of a tile level or stitch.
struct Placement {
    tile: usize,
    level: usize,
    edges: [usize; 4],
    edited: bool,
    mesh: Arc<MeshProduct>,
}

struct Fixture {
    placements: Vec<Placement>,
}

/// Tile index from column and row; page identity is `100 + index`.
fn tile_index(col: i32, row: i32) -> usize {
    (row * TILES + col) as usize
}

fn neighbours(tile: usize) -> [Option<usize>; 4] {
    let (col, row) = (tile as i32 % TILES, tile as i32 / TILES);
    let at = |c: i32, r: i32| {
        ((0..TILES).contains(&c) && (0..TILES).contains(&r)).then(|| tile_index(c, r))
    };
    [
        at(col - 1, row),
        at(col + 1, row),
        at(col, row - 1),
        at(col, row + 1),
    ]
}

fn fixture() -> &'static Fixture {
    static FIXTURE: OnceLock<Fixture> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        let scratch = Scratch::new("ground-fold");
        let meshes = scratch.join("source/meshes");
        std::fs::create_dir_all(&meshes).expect("mesh folder");
        let mut planned = Vec::new();
        for tile in 0..(TILES * TILES) as usize {
            let sides = neighbours(tile);
            for edited in [false, true] {
                if edited && tile != 1 {
                    continue;
                }
                planned.push((tile, 0, [0; 4], edited));
                planned.push((tile, 1, [1; 4], edited));
                // A stitch for every non-empty set of neighbours drawn finer.
                for mask in 1..16_usize {
                    if (0..4).any(|s| mask & (1 << s) != 0 && sides[s].is_none()) {
                        continue;
                    }
                    let edges = std::array::from_fn(|s| usize::from(mask & (1 << s) == 0));
                    planned.push((tile, 1, edges, edited));
                }
            }
        }
        for &(tile, level, edges, edited) in &planned {
            let (col, row) = (tile as i32 % TILES, tile as i32 / TILES);
            let fine_sides = edges.map(|edge| edge == 0);
            let tris = faces(if level == 0 { 1 } else { 2 }, fine_sides);
            write_gltf(
                &meshes,
                &name(tile, level, edges, edited),
                col,
                row,
                &tris,
                edited,
            );
        }
        let store = AssetStore::new(scratch.join("store"));
        let mut cooker = Cooker::open(CookConfig {
            source: scratch.join("source"),
            store: store.root().to_path_buf(),
            profiles: vec![Profile::Portable],
            quality: Quality::Fast,
            durability: Durability::Process,
        })
        .expect("cooker");
        assert_eq!(cooker.cook_all().expect("cook").failed, []);
        let head = store.read_head().expect("head").expect("published");
        let manifest = store.load_manifest(&head).expect("manifest");
        let placements = planned
            .into_iter()
            .map(|(tile, level, edges, edited)| {
                let entry = manifest
                    .resolve(
                        &format!("meshes/{}", name(tile, level, edges, edited)),
                        &[Profile::Portable],
                    )
                    .expect("cooked tile");
                let bytes =
                    thrum_asset::ProductBytes::copy_from(&store.map(&entry.product).expect("map"));
                Placement {
                    tile,
                    level,
                    edges,
                    edited,
                    mesh: Arc::new(MeshProduct::open(bytes).expect("mesh")),
                }
            })
            .collect();
        drop(cooker);
        drop(scratch);
        Fixture { placements }
    })
}

fn name(tile: usize, level: usize, edges: [usize; 4], edited: bool) -> String {
    format!(
        "tile-{tile}-level-{level}-edges-{}{}{}{}{}",
        edges[0],
        edges[1],
        edges[2],
        edges[3],
        if edited { "-edited" } else { "" }
    )
}

fn model(tile: usize) -> [[f32; 4]; 4] {
    let (col, row) = (tile as i32 % TILES, tile as i32 / TILES);
    let span = TILE as f32 * STEP;
    Mat4::from_translation(Vec3::new(col as f32 * span, 0.0, row as f32 * span)).to_cols_array_2d()
}

/// The configured surfaces and their ground layout, as `CookedConfig` holds them.
struct Surfaces {
    lods: Vec<MeshLod>,
    layout: Vec<GroundLayout>,
}

impl Fixture {
    /// The configured surfaces, listing tiles in `order`. Placement indices address
    /// `self.placements`. `edited` picks tile 1's edited geometry.
    fn lods(&self, order: &[usize], edited: bool) -> Surfaces {
        let surface_of = |tile: usize| order.iter().position(|&t| t == tile);
        let (lods, layout) = order
            .iter()
            .map(|&tile| {
                let wanted = |p: &Placement| p.tile == tile && (tile != 1 || p.edited == edited);
                let level = |l: usize| {
                    self.placements
                        .iter()
                        .position(|p| wanted(p) && p.level == l && p.edges == [l; 4])
                        .expect("plain level")
                };
                let span = TILE as f32 * STEP;
                let (col, row) = (tile as i32 % TILES, tile as i32 / TILES);
                let lod = MeshLod {
                    levels: vec![(level(0), 0.0), (level(1), 1.0)],
                    min: [col as f32 * span, -1.0, row as f32 * span],
                    max: [(col + 1) as f32 * span, 1.0, (row + 1) as f32 * span],
                    pixel_error: PIXEL_ERROR,
                };
                let layout = GroundLayout {
                    page: 100 + tile as u32,
                    neighbours: neighbours(tile).map(|n| n.and_then(surface_of)),
                    stitches: self
                        .placements
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| wanted(p) && p.level == 1 && p.edges != [1; 4])
                        .map(|(index, p)| Stitch {
                            level: 1,
                            edges: p.edges,
                            placement: index,
                        })
                        .collect(),
                };
                (lod, layout)
            })
            .unzip();
        Surfaces { lods, layout }
    }

    /// Admit every variant of a tile as one page generation.
    fn admit(
        &self,
        pages: &mut GroundPages,
        surfaces: &Surfaces,
        tile: usize,
        generation: u64,
    ) -> AdmitOutcome {
        let surface = surfaces
            .layout
            .iter()
            .position(|layout| layout.page == 100 + tile as u32)
            .expect("tile");
        let (lod, layout) = (&surfaces.lods[surface], &surfaces.layout[surface]);
        let mut variants: Vec<PageVariant> = lod
            .levels
            .iter()
            .enumerate()
            .map(|(level, &(index, _))| PageVariant {
                level: level as u16,
                stitch: 0,
                mesh: Arc::clone(&self.placements[index].mesh),
                model: model(tile),
            })
            .collect();
        variants.extend(
            layout
                .stitches
                .iter()
                .enumerate()
                .map(|(n, stitch)| PageVariant {
                    level: stitch.level as u16,
                    stitch: n as u16 + 1,
                    mesh: Arc::clone(&self.placements[stitch.placement].mesh),
                    model: model(tile),
                }),
        );
        pages
            .admit(100 + tile as u32, generation, variants)
            .expect("admit")
    }

    /// The independent scan: decode each selected placement's triangles in world metres.
    fn decoded(&self, selection: &GroundSelection) -> Vec<(u32, u32, [[f32; 3]; 3])> {
        let mut out = Vec::new();
        for page in selection.pages() {
            let placement = &self.placements[page.placement];
            let offset = Mat4::from_cols_array_2d(&model(placement.tile));
            let positions = placement.mesh.positions();
            for (face, tri) in placement
                .mesh
                .indices()
                .as_chunks::<3>()
                .0
                .iter()
                .enumerate()
            {
                let corners = std::array::from_fn(|k| {
                    offset
                        .transform_point3(Vec3::from_array(positions[tri[k] as usize]))
                        .to_array()
                });
                out.push((page.key.page, face as u32, corners));
            }
        }
        out.sort_by_key(|&(page, face, _)| (page, face));
        out
    }
}

fn frame(camera: [f32; 3]) -> ContributionFrame {
    let projection =
        glam::camera::rh::proj::directx::perspective(std::f32::consts::FRAC_PI_2, 1.0, 0.1, 1000.0)
            * glam::camera::rh::view::look_at_mat4(
                Vec3::from_array(camera),
                Vec3::new(8.0, 0.0, 8.0),
                Vec3::Y,
            );
    ContributionFrame {
        time: EffectTime {
            epoch: 1,
            timeline: 1,
            tick: 0,
            tick_duration: Duration::from_secs(1),
            alpha: 1.0,
            display_phase: 1.0,
            capture: false,
        },
        exposure_side: 0,
        environment: None,
        view_proj: projection.to_cols_array_2d(),
        unjittered_view_proj: projection.to_cols_array_2d(),
        sun_casters: None,
        sun_layers: SunLayers::default(),
        render_extent: [1000, 1000],
        view_uniform_offset: 0,
        camera,
        generation: 1,
        history_reset: false,
    }
}

/// Independent closed point-in-triangle height in f64.
fn scan_height(c: [[f32; 3]; 3], x: f32, z: f32) -> Option<f64> {
    let p = c.map(|v| v.map(f64::from));
    let (x, z) = (f64::from(x), f64::from(z));
    let area = |a: [f64; 3], b: [f64; 3], q: (f64, f64)| {
        (b[0] - a[0]) * (q.1 - a[2]) - (b[2] - a[2]) * (q.0 - a[0])
    };
    let total = area(p[0], p[1], (p[2][0], p[2][2]));
    let w0 = area(p[1], p[2], (x, z)) / total;
    let w1 = area(p[2], p[0], (x, z)) / total;
    let w2 = area(p[0], p[1], (x, z)) / total;
    let eps = 1e-6;
    (w0 >= -eps && w1 >= -eps && w2 >= -eps).then(|| w0 * p[0][1] + w1 * p[1][1] + w2 * p[2][1])
}

/// Independent triangle and axis-aligned square overlap: separating axes of both shapes.
fn scan_overlaps(c: [[f32; 3]; 3], centre: [f32; 2], radius: f32) -> bool {
    let t = c.map(|v| [f64::from(v[0]), f64::from(v[2])]);
    let (lo, hi) = (
        [f64::from(centre[0] - radius), f64::from(centre[1] - radius)],
        [f64::from(centre[0] + radius), f64::from(centre[1] + radius)],
    );
    for axis in 0..2 {
        let min = t.iter().map(|v| v[axis]).fold(f64::INFINITY, f64::min);
        let max = t.iter().map(|v| v[axis]).fold(f64::NEG_INFINITY, f64::max);
        if max < lo[axis] - 1e-6 || min > hi[axis] + 1e-6 {
            return false;
        }
    }
    let square = [
        [lo[0], lo[1]],
        [hi[0], lo[1]],
        [hi[0], hi[1]],
        [lo[0], hi[1]],
    ];
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        let normal = [b[1] - a[1], a[0] - b[0]];
        let dot = |v: [f64; 2]| v[0] * normal[0] + v[1] * normal[1];
        let other = dot(t[(k + 2) % 3]);
        let edge = dot(a);
        let sign = (other - edge).signum();
        if square.iter().all(|&v| (dot(v) - edge) * sign < -1e-6) {
            return false;
        }
    }
    true
}

fn square(centre: [f32; 2], radius: f32) -> [[f32; 2]; 4] {
    let [x, z] = centre;
    [
        [x - radius, z - radius],
        [x + radius, z - radius],
        [x + radius, z + radius],
        [x - radius, z + radius],
    ]
}

/// The six locations of the design: fold, raised interior vertex, seam, corner, outer edge and
/// just outside, in world metres.
const LOCATIONS: [(&str, [f32; 2]); 6] = [
    ("fold", [1.0, 1.0]),
    ("raised vertex", [2.0, 2.0]),
    ("seam", [8.0, 1.5]),
    ("corner", [8.0, 8.0]),
    ("outer edge", [16.0, 6.0]),
    ("just outside", [16.05, 6.0]),
];

const CAMERAS: [(&str, [f32; 3]); 4] = [
    ("far", [100.0, 60.0, 100.0]),
    ("near west tile", [1.0, 1.5, 1.0]),
    ("near east tile", [15.0, 1.5, 1.0]),
    ("far again", [100.0, 60.0, 100.0]),
];

fn pinned(f: &Fixture, lods: &Surfaces, selection: &Arc<GroundSelection>) -> GroundReader {
    let mut pages = GroundPages::new();
    for tile in 0..4 {
        f.admit(&mut pages, lods, tile, 1);
    }
    GroundReader::pin(Arc::clone(selection), &pages)
}

/// Compare the reader and the draw caller with the independent scan at every location.
fn compare(
    f: &Fixture,
    lods: &Surfaces,
    selection: &Arc<GroundSelection>,
    report: &mut String,
) -> BTreeMap<&'static str, Option<f32>> {
    let reader = pinned(f, lods, selection);
    assert!(reader.complete());
    let decoded = f.decoded(selection);
    // The tile draw caller: what the cooked draw submits for each selected page.
    let mut drawn: Vec<_> = reader
        .drawn_faces()
        .map(|hit| (hit.face.page.page, hit.face.face, hit.corners))
        .collect();
    drawn.sort_by_key(|&(page, face, _)| (page, face));
    assert_eq!(
        drawn, decoded,
        "the draw caller submits exactly the decoded selected triangles"
    );
    for page in selection.pages() {
        assert_eq!(
            page.key.page,
            100 + f.placements[page.placement].tile as u32
        );
    }
    let mut heights = BTreeMap::new();
    let mut footprint = Footprint::default();
    for (label, [x, z]) in LOCATIONS {
        let scan = decoded
            .iter()
            .find_map(|&(page, face, corners)| scan_height(corners, x, z).map(|y| (page, face, y)));
        let mut visits = Visits::default();
        let located = reader.locate(x, z, &mut visits);
        match (located, scan) {
            (Located::Hit(hit), Some((page, face, y))) => {
                assert_eq!(
                    (hit.face.page.page, hit.face.face),
                    (page, face),
                    "{label}: tie order"
                );
                assert!(
                    (f64::from(hit.point[1]) - y).abs() < 1e-5,
                    "{label}: height {} vs {y}",
                    hit.point[1]
                );
                assert_eq!(hit.face.page, selection.page(page).expect("page").key);
                heights.insert(label, Some(hit.point[1]));
                // Every face meeting the point gives the same height: shared edges are identical.
                for &(_, _, corners) in &decoded {
                    if let Some(other) = scan_height(corners, x, z) {
                        assert!((other - y).abs() < 1e-5, "{label}: crack {other} vs {y}");
                    }
                }
            }
            (Located::Outside, None) => {
                heights.insert(label, None);
            }
            (located, scan) => panic!("{label}: reader {located:?}, scan {scan:?}"),
        }
        let area = square([x, z], 0.3);
        reader.footprint(&area, &mut footprint);
        let mut expected: Vec<_> = decoded
            .iter()
            .filter(|&&(_, _, corners)| scan_overlaps(corners, [x, z], 0.3))
            .map(|&(page, face, _)| (page, face))
            .collect();
        expected.sort_unstable();
        let found: Vec<_> = footprint
            .faces
            .iter()
            .map(|hit| (hit.face.page.page, hit.face.face))
            .collect();
        assert_eq!(found, expected, "{label}: footprint faces");
        assert!(footprint.complete());
        assert_eq!(
            footprint.outside,
            label == "just outside" || label == "outer edge",
            "{label}: outside flag"
        );
        let sides: std::collections::BTreeSet<_> = found.iter().map(|&(page, _)| page).collect();
        writeln!(
            report,
            "  {label:<14} located {:?} footprint {} faces on pages {sides:?} visits {:?}",
            heights[label],
            found.len(),
            footprint.visits
        )
        .expect("report");
    }
    heights
}

#[test]
fn faces_both_callers_match_the_decoded_selected_triangles_through_refine_coarsen_and_restitch() {
    let f = fixture();
    let order = [0, 1, 2, 3];
    let lods = f.lods(&order, false);
    let mut selector = GroundSelector::default();
    let mut report = String::from("GROUND faces\n");
    let mut previous: Option<Arc<GroundSelection>> = None;
    let mut by_view = Vec::new();
    for (view, camera) in CAMERAS {
        let selection =
            Arc::clone(selector.select(&lods.lods, &lods.layout, &frame(camera), 1, &[1; 4]));
        let keys: Vec<_> = selection
            .pages()
            .iter()
            .map(|p| (p.key.page, p.key.level, p.key.stitch))
            .collect();
        writeln!(report, "view {view}: (page, level, stitch) {keys:?}").expect("report");
        if let Some(previous) = &previous {
            let changed: Vec<_> = selection.changed(previous).map(|key| key.page).collect();
            writeln!(report, "  changed keys {changed:?}").expect("report");
        }
        let heights = compare(f, &lods, &selection, &mut report);
        for (label, [x, z]) in LOCATIONS {
            writeln!(
                report,
                "  gameplay {label:<14} fine {:?}",
                fine_height(x, z)
            )
            .expect("report");
        }
        by_view.push((view, Arc::clone(&selection), heights));
        previous = Some(selection);
    }
    let level = |s: &GroundSelection, page: u32| {
        s.page(page)
            .map(|p| (p.key.level, p.key.stitch))
            .expect("page")
    };
    let (far, near_west, near_east, far_again) =
        (&by_view[0].1, &by_view[1].1, &by_view[2].1, &by_view[3].1);
    // Both detail directions: refine the west tile, coarsen it again as the east tile refines.
    assert_eq!(level(far, 100), (1, 0));
    assert_eq!(level(near_west, 100), (0, 0));
    assert_eq!(level(near_east, 100).0, 1);
    assert_eq!(level(near_east, 101), (0, 0));
    assert_eq!(level(far_again, 101), (1, 0));
    // Edge-only changes: neighbours keep their level and restitch, and report a changed key.
    assert_eq!(level(near_west, 101).0, 1);
    assert_ne!(level(near_west, 101).1, 0);
    assert_ne!(level(near_west, 102).1, 0);
    assert_ne!(
        level(near_east, 100).1,
        0,
        "the west tile coarsens with a stitch to the fine east tile"
    );
    let changed: Vec<_> = near_west.changed(far).map(|key| key.page).collect();
    assert_eq!(changed, [100, 101, 102]);
    assert_eq!(far_again.changed(far).count(), 0);
    // A real fine versus coarse difference at the fold and raised vertex, and on the seam.
    let h = |view: usize, label: &str| by_view[view].2[label].expect(label);
    assert!(
        (h(0, "raised vertex") - 0.0).abs() < 1e-6 && (h(1, "raised vertex") - 1.0).abs() < 1e-6
    );
    assert!((h(0, "fold") - 0.0).abs() < 1e-6 && (h(1, "fold") - 0.5).abs() < 1e-6);
    assert!(
        (h(0, "seam") - h(1, "seam")).abs() > 0.1,
        "the seam follows the restitched edge"
    );
    assert!((h(1, "seam") - fine_height(8.0, 1.5).expect("fine")).abs() < 1e-6);
    // Invariant gameplay samples: the fine source does not follow the view.
    assert_eq!(fine_height(1.0, 1.0), Some(0.5));
    assert_eq!(fine_height(2.0, 2.0), Some(1.0));
    assert_eq!(fine_height(16.05, 6.0), None);
    // Reordered tiles give the same keys, faces and answers.
    let reordered = [3, 1, 0, 2];
    let lods_reordered = f.lods(&reordered, false);
    let mut other = GroundSelector::default();
    for (index, (_, camera)) in CAMERAS.into_iter().enumerate() {
        let selection = Arc::clone(other.select(
            &lods_reordered.lods,
            &lods_reordered.layout,
            &frame(camera),
            1,
            &[1; 4],
        ));
        let mut keys: Vec<_> = selection.pages().iter().map(|p| p.key).collect();
        let mut expected: Vec<_> = by_view[index].1.pages().iter().map(|p| p.key).collect();
        keys.sort();
        expected.sort();
        // Stitch indices are positions in each surface's own stitch list, identical here because
        // the lists are built in the same tile-local order.
        assert_eq!(keys, expected);
        let mut ignored = String::new();
        let heights = compare(f, &lods_reordered, &selection, &mut ignored);
        assert_eq!(heights, by_view[index].2);
    }
    println!("{report}");
}

#[test]
fn faces_the_cooked_draw_rule_needs_stitches_only_where_a_neighbour_is_finer() {
    let f = fixture();
    let lods = f.lods(&[0, 1, 2, 3], false);
    for levels in [
        [0, 0, 0, 0],
        [1, 1, 1, 1],
        [0, 1, 1, 1],
        [1, 0, 0, 1],
        [1, 1, 1, 0],
    ] {
        let chosen: Vec<_> = levels.iter().map(|&l| (l, true)).collect();
        let selection = Arc::new(GroundSelection::from_levels(
            &lods.lods,
            &lods.layout,
            1,
            &[1; 4],
            &chosen,
        ));
        let mut ignored = String::new();
        compare(f, &lods, &selection, &mut ignored);
        for page in selection.pages() {
            let tile = (page.key.page - 100) as usize;
            let placement = &f.placements[page.placement];
            let finer = neighbours(tile)
                .iter()
                .any(|n| n.is_some_and(|n| levels[n] < levels[tile]));
            assert_eq!(placement.level, levels[tile]);
            assert_eq!(page.key.stitch != 0, finer, "tile {tile} under {levels:?}");
        }
    }
}

#[test]
#[expect(
    clippy::too_many_lines,
    reason = "one page lifecycle, step by step, reads best as a single story"
)]
fn pages_partial_replaced_evicted_reused_and_returned_never_mix_generations() {
    let f = fixture();
    let lods = f.lods(&[0, 1, 2, 3], false);
    let edited_lods = f.lods(&[0, 1, 2, 3], true);
    let levels = [(0, true), (1, true), (1, true), (1, true)];
    let selection = Arc::new(GroundSelection::from_levels(
        &lods.lods,
        &lods.layout,
        1,
        &[1; 4],
        &levels,
    ));
    let mut report = String::from("GROUND pages\n");
    let mut visits = Visits::default();
    let mut footprint = Footprint::default();

    // Partial admission: the west tiles only.
    let mut pages = GroundPages::new();
    assert_eq!(
        f.admit(&mut pages, &lods, 0, 1),
        AdmitOutcome::Inserted { slot: 0 }
    );
    assert_eq!(
        f.admit(&mut pages, &lods, 2, 1),
        AdmitOutcome::Inserted { slot: 1 }
    );
    let partial = GroundReader::pin(Arc::clone(&selection), &pages);
    assert!(!partial.complete());
    assert_eq!(
        partial.locate(12.0, 2.0, &mut visits),
        Located::Missing(MissingPage {
            page: 101,
            required: 1,
            resident: None
        })
    );
    assert!(matches!(
        partial.locate(2.0, 2.0, &mut visits),
        Located::Hit(_)
    ));
    assert_eq!(partial.locate(-0.5, 2.0, &mut visits), Located::Outside);
    partial.footprint(&square([8.0, 1.5], 0.3), &mut footprint);
    assert!(!footprint.complete() && !footprint.outside);
    assert!(
        footprint.faces.iter().all(|hit| hit.face.page.page == 100) && !footprint.faces.is_empty()
    );
    assert_eq!(
        footprint.missing().collect::<Vec<_>>(),
        [MissingPage {
            page: 101,
            required: 1,
            resident: None
        }]
    );
    writeln!(
        report,
        "partial: missing {:?}, footprint faces {} from page 100",
        partial.missing().collect::<Vec<_>>(),
        footprint.faces.len()
    )
    .expect("report");

    // Complete admission; an unchanged re-admission is reused with no new indexing.
    f.admit(&mut pages, &lods, 1, 1);
    f.admit(&mut pages, &lods, 3, 1);
    let indexed = pages.indexed_faces();
    let page0 = Arc::clone(pages.get(100).expect("page"));
    assert_eq!(
        f.admit(&mut pages, &lods, 0, 1),
        AdmitOutcome::Reused { slot: 0 }
    );
    assert!(Arc::ptr_eq(&page0, pages.get(100).expect("page")));
    assert_eq!(pages.indexed_faces(), indexed);
    let held = GroundReader::pin(Arc::clone(&selection), &pages);
    assert!(held.complete());
    let Located::Hit(before) = held.locate(12.0, 4.0, &mut visits) else {
        panic!("east tile resident");
    };
    let index_bytes = pages.index_bytes();
    let by_level: Vec<_> = pages
        .iter()
        .map(|page| (page.page(), page.index_bytes_by_level()))
        .collect();
    writeln!(report, "index bytes {index_bytes}, by page and level {by_level:?}, selection metadata {} bytes for {} pages", selection.metadata_bytes(), selection.pages().len()).expect("report");

    // Visits and allocations on a held selection.
    held.footprint(&square([8.0, 8.0], 0.3), &mut footprint);
    let ((), held_allocations) = count(|| {
        for (_, [x, z]) in LOCATIONS {
            let mut one = Visits::default();
            std::hint::black_box(held.locate(x, z, &mut one));
            held.footprint(&square([x, z], 0.3), &mut footprint);
        }
    });
    assert_eq!(
        held_allocations.count, 0,
        "a held selection reads without allocating"
    );
    let mut corner = Visits::default();
    held.locate(8.0, 8.0, &mut corner);
    held.footprint(&square([8.0, 8.0], 0.3), &mut footprint);
    assert!(
        corner.cells <= 4 && corner.faces <= 40,
        "one lookup reads one cell per page: {corner:?}"
    );
    writeln!(report, "held: allocations {held_allocations:?}, corner lookup visits {corner:?}, corner footprint visits {:?}", footprint.visits).expect("report");

    // Replacement with changed heights under the reused page identity.
    let edit_indexed = pages.indexed_faces();
    let (outcome, edit_allocations) = count(|| f.admit(&mut pages, &edited_lods, 1, 2));
    assert_eq!(
        outcome,
        AdmitOutcome::Replaced {
            slot: 2,
            previous: 1
        }
    );
    let edit_faces = pages.indexed_faces() - edit_indexed;
    assert_eq!(
        edit_faces,
        pages.get(101).expect("page").faces() as u64,
        "only the edited page is indexed again"
    );
    assert!(
        Arc::ptr_eq(&page0, pages.get(100).expect("page")),
        "unchanged pages are reused"
    );
    // The reader pinned before the edit keeps generation 1 whole.
    assert_eq!(held.locate(12.0, 4.0, &mut visits), Located::Hit(before));
    // The old selection against the new pages reports the page missing rather than mixing.
    let stale = GroundReader::pin(Arc::clone(&selection), &pages);
    assert_eq!(
        stale.locate(12.0, 4.0, &mut visits),
        Located::Missing(MissingPage {
            page: 101,
            required: 1,
            resident: Some(2)
        })
    );
    stale.footprint(&square([8.0, 4.0], 0.3), &mut footprint);
    assert!(
        footprint
            .faces
            .iter()
            .all(|hit| hit.face.page.generation == 1 && hit.face.page.page != 101)
    );
    assert!(!footprint.complete());
    // A selection for generation 2 reads the edited heights; its changed keys are the one page.
    let edited = Arc::new(GroundSelection::from_levels(
        &edited_lods.lods,
        &edited_lods.layout,
        1,
        &[1, 2, 1, 1],
        &levels,
    ));
    assert_eq!(
        edited
            .changed(&selection)
            .map(|key| key.page)
            .collect::<Vec<_>>(),
        [101]
    );
    let current = GroundReader::pin(Arc::clone(&edited), &pages);
    let Located::Hit(after) = current.locate(12.0, 4.0, &mut visits) else {
        panic!("edited page resident");
    };
    assert_eq!(after.face.page.generation, 2);
    assert!(
        (after.point[1] - before.point[1]).abs() > 0.1,
        "the edit changed the drawn height"
    );
    writeln!(report, "edit: page 101 generation 1 -> 2, indexed {edit_faces} faces, allocations {edit_allocations:?}, height at (12, 4) {} -> {}", before.point[1], after.point[1]).expect("report");

    // Eviction, slot reuse by another page, and return.
    assert_eq!(pages.evict(103), Some(3));
    let evicted = GroundReader::pin(Arc::clone(&edited), &pages);
    assert_eq!(
        evicted.locate(12.0, 12.0, &mut visits),
        Located::Missing(MissingPage {
            page: 103,
            required: 1,
            resident: None
        })
    );
    let other = [PageVariant {
        level: 0,
        stitch: 0,
        mesh: Arc::clone(&f.placements[lods.lods[3].levels[0].0].mesh),
        model: model(3),
    }];
    assert_eq!(
        pages.admit(900, 1, other).expect("other page"),
        AdmitOutcome::Inserted { slot: 3 }
    );
    let reused = GroundReader::pin(Arc::clone(&edited), &pages);
    assert_eq!(
        reused.locate(12.0, 12.0, &mut visits),
        Located::Missing(MissingPage {
            page: 103,
            required: 1,
            resident: None
        }),
        "a reused slot never answers for the page that left it"
    );
    assert_eq!(pages.evict(900), Some(3));
    assert_eq!(
        f.admit(&mut pages, &lods, 3, 1),
        AdmitOutcome::Inserted { slot: 3 }
    );
    let returned = GroundReader::pin(Arc::clone(&edited), &pages);
    assert!(returned.complete());
    let Located::Hit(back) = returned.locate(12.0, 12.0, &mut visits) else {
        panic!("returned page");
    };
    let Located::Hit(original) = held.locate(12.0, 12.0, &mut visits) else {
        panic!("original page");
    };
    assert_eq!(back, original);
    writeln!(report, "evicted 103 from slot 3, page 900 reused slot 3, 103 returned to slot 3 with identical answers").expect("report");

    // A discarded submission does not advance the accepted selection.
    let mut history = GroundHistory::default();
    history.record(Arc::clone(&selection));
    history.submitted();
    history.record(Arc::clone(&edited));
    history.discarded();
    assert!(Arc::ptr_eq(
        history.accepted().expect("accepted"),
        &selection
    ));
    assert!(!history.continues(&edited.page(101).expect("page").key));
    history.record(Arc::clone(&edited));
    history.submitted();
    assert!(Arc::ptr_eq(history.accepted().expect("accepted"), &edited));
    writeln!(
        report,
        "discard: accepted selection unchanged; next submission accepted"
    )
    .expect("report");
    println!("{report}");
}
