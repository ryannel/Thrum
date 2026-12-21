//! WP26.1: explicit lightmap layout generation, non-overlapping padded atlases, texel density
//! bounds, unchanged material coordinates and per-chart mip filtering.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use glam::{DMat4, DVec2, DVec3};
use thrum_asset::lightmap_layout::{LightmapLayout, TexelRect};
use thrum_asset::{AssetStore, ContentHash, MeshProduct, Profile};
use thrum_cook::lightmap::{
    LayoutInstance, LayoutRequest, LayoutSettings, mip_chain, request_layout,
};
use thrum_cook::{Cas, CookConfig, Cooker, Durability, Quality};

fn write_gltf(
    directory: &Path,
    name: &str,
    positions: &[[f32; 3]],
    uvs: &[[f32; 2]],
    indices: &[u32],
) {
    assert_eq!(positions.len(), uvs.len());
    let mut bin = Vec::new();
    bin.extend_from_slice(bytemuck::cast_slice(positions));
    let uv_offset = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(uvs));
    let index_offset = bin.len();
    bin.extend_from_slice(bytemuck::cast_slice(indices));
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    for p in positions {
        for axis in 0..3 {
            min[axis] = min[axis].min(p[axis]);
            max[axis] = max[axis].max(p[axis]);
        }
    }
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"TEXCOORD_0":1}},"indices":2}}]}}],
"buffers":[{{"uri":"{name}.bin","byteLength":{len}}}],
"bufferViews":[
  {{"buffer":0,"byteOffset":0,"byteLength":{uv_offset}}},
  {{"buffer":0,"byteOffset":{uv_offset},"byteLength":{uv_len}}},
  {{"buffer":0,"byteOffset":{index_offset},"byteLength":{index_len}}}
],
"accessors":[
  {{"bufferView":0,"componentType":5126,"count":{count},"type":"VEC3","min":[{min0},{min1},{min2}],"max":[{max0},{max1},{max2}]}},
  {{"bufferView":1,"componentType":5126,"count":{count},"type":"VEC2"}},
  {{"bufferView":2,"componentType":5125,"count":{index_count},"type":"SCALAR"}}
]}}"#,
        len = bin.len(),
        uv_len = index_offset - uv_offset,
        index_len = bin.len() - index_offset,
        count = positions.len(),
        index_count = indices.len(),
        min0 = min[0],
        min1 = min[1],
        min2 = min[2],
        max0 = max[0],
        max1 = max[1],
        max2 = max[2],
    );
    std::fs::write(directory.join(format!("{name}.bin")), &bin).expect("write bin");
    std::fs::write(directory.join(format!("{name}.gltf")), &json).expect("write gltf");
}

fn push_quad(
    positions: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    indices: &mut Vec<u32>,
    corners: [[f32; 3]; 4],
    quad_uvs: [[f32; 2]; 4],
) {
    let base = u32::try_from(positions.len()).expect("vertex count fits u32");
    positions.extend_from_slice(&corners);
    uvs.extend_from_slice(&quad_uvs);
    indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
}

fn unit_uvs() -> [[f32; 2]; 4] {
    [[0., 0.], [1., 0.], [1., 1.], [0., 1.]]
}

fn square_mesh(side: f32) -> (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>) {
    let (mut p, mut u, mut i) = (Vec::new(), Vec::new(), Vec::new());
    push_quad(
        &mut p,
        &mut u,
        &mut i,
        [
            [0., 0., 0.],
            [side, 0., 0.],
            [side, 0., side],
            [0., 0., side],
        ],
        unit_uvs(),
    );
    (p, u, i)
}

fn room_mesh() -> (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>) {
    let (mut p, mut u, mut i) = (Vec::new(), Vec::new(), Vec::new());
    let (w, h) = (4.0_f32, 3.0_f32);
    // Floor (y = 0, normal +Y)
    push_quad(
        &mut p,
        &mut u,
        &mut i,
        [[0., 0., 0.], [0., 0., w], [w, 0., w], [w, 0., 0.]],
        unit_uvs(),
    );
    // Four walls facing inward
    push_quad(
        &mut p,
        &mut u,
        &mut i,
        [[0., 0., 0.], [w, 0., 0.], [w, h, 0.], [0., h, 0.]],
        unit_uvs(),
    );
    push_quad(
        &mut p,
        &mut u,
        &mut i,
        [[w, 0., 0.], [w, 0., w], [w, h, w], [w, h, 0.]],
        unit_uvs(),
    );
    push_quad(
        &mut p,
        &mut u,
        &mut i,
        [[w, 0., w], [0., 0., w], [0., h, w], [w, h, w]],
        unit_uvs(),
    );
    push_quad(
        &mut p,
        &mut u,
        &mut i,
        [[0., 0., w], [0., 0., 0.], [0., h, 0.], [0., h, w]],
        unit_uvs(),
    );
    (p, u, i)
}

type MeshSpec<'a> = (&'a str, Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u32>);

fn cook_meshes(
    meshes: &[MeshSpec<'_>],
) -> (
    thrum_test_support::Scratch,
    Cas,
    HashMap<String, ContentHash>,
) {
    let root = thrum_test_support::Scratch::new("lightmap-layout");
    let source = root.join("source");
    let mesh_dir = source.join("meshes");
    std::fs::create_dir_all(&mesh_dir).expect("create mesh dir");
    for (name, positions, uvs, indices) in meshes {
        write_gltf(&mesh_dir, name, positions, uvs, indices);
    }
    let store_dir = root.join("store");
    let config = CookConfig {
        source,
        store: store_dir.clone(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    };
    let report = Cooker::open(config)
        .expect("open cooker")
        .cook_all()
        .expect("cook meshes");
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let head = report.published.expect("published");
    let store = AssetStore::new(&store_dir);
    let manifest = store.load_manifest(&head).expect("manifest");
    let mut hashes = HashMap::new();
    for (name, _, _, _) in meshes {
        let entry = manifest
            .resolve(&format!("meshes/{name}"), &[Profile::Portable])
            .expect("mesh entry");
        hashes.insert((*name).to_owned(), entry.product);
    }
    let cas = Cas::open(&store_dir, Durability::Process).expect("open cas");
    (root, cas, hashes)
}

fn rects_overlap(a: TexelRect, b: TexelRect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

fn verify_layout(store: &AssetStore, layout: &LightmapLayout<'_>, settings: LayoutSettings) {
    assert_eq!(layout.meta().texels_per_unit, settings.texels_per_unit);
    assert_eq!(layout.meta().atlas_limit, settings.atlas_limit);
    assert_eq!(layout.meta().max_levels, settings.max_levels);
    assert_eq!(layout.meta().padding, settings.padding);

    // Every atlas respects the device limit and is power-of-two.
    for atlas in layout.atlases() {
        assert!(atlas.width.is_power_of_two());
        assert!(atlas.height.is_power_of_two());
        assert!(atlas.width <= settings.atlas_limit);
        assert!(atlas.height <= settings.atlas_limit);
    }

    // Independent rasterisation of every chart including padding: at most one chart per texel.
    let mut counts: Vec<Vec<u32>> = layout
        .atlases()
        .iter()
        .map(|a| vec![0_u32; (a.width as usize) * (a.height as usize)])
        .collect();
    for chart in layout.charts() {
        assert!(
            chart.interior[2] >= 2 && chart.interior[3] >= 2,
            "chart interior {:?} smaller than 2x2",
            chart.interior
        );
        let atlas = &layout.atlases()[chart.atlas as usize];
        let grid = &mut counts[chart.atlas as usize];
        let [x, y, w, h] = chart.allocation.map(|v| v as usize);
        for row in y..y + h {
            for col in x..x + w {
                let slot = &mut grid[row * atlas.width as usize + col];
                *slot += 1;
                assert!(
                    *slot <= 1,
                    "atlas {} texel ({col}, {row}) claimed by {} charts",
                    chart.atlas,
                    *slot
                );
            }
        }
    }

    // Each instance has its own disjoint region.
    let instances: Vec<_> = layout.instances().collect();
    let mut seen_charts = HashSet::new();
    for (i, a) in instances.iter().enumerate() {
        for c in a.first_chart..a.first_chart + a.charts.len() {
            assert!(
                seen_charts.insert(c),
                "chart {c} shared by multiple instances"
            );
        }
        for b in &instances[i + 1..] {
            for ca in a.charts {
                for cb in b.charts {
                    if ca.atlas == cb.atlas {
                        assert!(
                            !rects_overlap(ca.allocation, cb.allocation),
                            "instances `{}` and `{}` overlap in atlas {}",
                            a.id,
                            b.id,
                            ca.atlas
                        );
                    }
                }
            }
        }
    }

    // Each surface's texels per unit of world area are within 25% of the scene's density.
    let target_density_sq = f64::from(settings.texels_per_unit).powi(2);
    for instance in &instances {
        let bytes = store.map(&instance.mesh).expect("map mesh");
        let mesh = MeshProduct::open(bytes).expect("open mesh");
        let matrix = DMat4::from_cols_array(&instance.transform);
        let positions = mesh.positions();
        let indices = mesh.indices();
        assert_eq!(instance.corners.len(), indices.len());
        assert_eq!(instance.triangle_charts.len(), indices.len() / 3);

        let mut world_area_by_chart = vec![0.0_f64; instance.charts.len()];
        let mut texel_area_by_chart = vec![0.0_f64; instance.charts.len()];
        for (t, &global_chart) in instance.triangle_charts.iter().enumerate() {
            let local_chart = global_chart as usize - instance.first_chart;
            let chart = &instance.charts[local_chart];
            let atlas = &layout.atlases()[chart.atlas as usize];
            let dims = DVec2::new(f64::from(atlas.width), f64::from(atlas.height));
            let wp = [0, 1, 2].map(|k| {
                let p = positions[indices[t * 3 + k] as usize];
                matrix.transform_point3(DVec3::from(p.map(f64::from)))
            });
            let w_area = (wp[1] - wp[0]).cross(wp[2] - wp[0]).length() * 0.5;
            let tp = [0, 1, 2].map(|k| {
                let [u, v] = instance.corners[t * 3 + k];
                let pt = DVec2::new(f64::from(u), f64::from(v)) * dims;
                let [ix, iy, iw, ih] = chart.interior.map(f64::from);
                assert!(
                    pt.x >= ix - 1e-3
                        && pt.x <= ix + iw + 1e-3
                        && pt.y >= iy - 1e-3
                        && pt.y <= iy + ih + 1e-3,
                    "corner {pt:?} outside interior {:?}",
                    chart.interior
                );
                pt
            });
            let t_area = (tp[1] - tp[0]).perp_dot(tp[2] - tp[0]).abs() * 0.5;
            world_area_by_chart[local_chart] += w_area;
            texel_area_by_chart[local_chart] += t_area;
        }
        for (local_chart, (&w_area, &t_area)) in world_area_by_chart
            .iter()
            .zip(&texel_area_by_chart)
            .enumerate()
        {
            assert!(w_area > 0.0, "chart {local_chart} has zero world area");
            let measured = t_area / w_area;
            let rel_err = (measured - target_density_sq).abs() / target_density_sq;
            assert!(
                rel_err <= 0.25,
                "instance `{}` chart {local_chart}: density {measured:.3} vs target {target_density_sq:.3} (rel err {:.1}%)",
                instance.id,
                rel_err * 100.0
            );
        }
    }
}

fn material_uv_bytes(mesh: &MeshProduct) -> Vec<u8> {
    mesh.attributes()
        .iter()
        .flat_map(|a| bytemuck::bytes_of(&a.uv).iter().copied())
        .collect()
}

#[test]
fn room_walls_and_floor_keep_material_uvs_unchanged() {
    let (p, u, i) = room_mesh();
    let (_root, cas, hashes) = cook_meshes(&[("room", p, u, i)]);
    let mesh_hash = hashes["room"];

    // Snapshot raw mesh bytes and material UVs before the layout request.
    let before_bytes = cas.store().map(&mesh_hash).expect("map before").to_vec();
    let before_mesh = MeshProduct::open(cas.store().map(&mesh_hash).expect("map")).expect("mesh");
    let before_uv_bytes = material_uv_bytes(&before_mesh);

    let settings = LayoutSettings {
        texels_per_unit: 8.0,
        atlas_limit: 512,
        max_levels: 4,
        padding: 1,
    };
    let request = LayoutRequest {
        settings,
        instances: vec![LayoutInstance {
            id: "room".into(),
            mesh: mesh_hash,
            transform: DMat4::IDENTITY.to_cols_array(),
        }],
    };
    let report = request_layout(&cas, &request).expect("request layout");
    assert!(!report.reused);

    // Material coordinates and cooked mesh product bytes are byte-for-byte unchanged.
    let after_bytes = cas.store().map(&mesh_hash).expect("map after");
    assert_eq!(&*after_bytes, before_bytes.as_slice());
    let after_mesh = MeshProduct::open(after_bytes).expect("open after");
    let after_uv_bytes = material_uv_bytes(&after_mesh);
    assert_eq!(after_uv_bytes, before_uv_bytes);

    let layout_bytes = cas.store().map(&report.product).expect("map layout");
    let layout = LightmapLayout::open(&layout_bytes).expect("open layout");
    assert_eq!(layout.charts().len(), 5, "floor + 4 walls = 5 charts");
    verify_layout(cas.store(), &layout, settings);
}

#[test]
fn two_instances_under_different_transforms_get_distinct_regions() {
    let (p, u, i) = square_mesh(2.0);
    let (_root, cas, hashes) = cook_meshes(&[("panel", p, u, i)]);
    let mesh_hash = hashes["panel"];

    let settings = LayoutSettings {
        texels_per_unit: 8.0,
        atlas_limit: 512,
        max_levels: 4,
        padding: 1,
    };
    let moved = DMat4::from_scale_rotation_translation(
        DVec3::splat(1.5),
        glam::DQuat::from_rotation_y(0.7),
        DVec3::new(5.0, 1.0, -3.0),
    );
    let request = LayoutRequest {
        settings,
        instances: vec![
            LayoutInstance {
                id: "panel_a".into(),
                mesh: mesh_hash,
                transform: DMat4::IDENTITY.to_cols_array(),
            },
            LayoutInstance {
                id: "panel_b".into(),
                mesh: mesh_hash,
                transform: moved.to_cols_array(),
            },
        ],
    };
    let report = request_layout(&cas, &request).expect("request layout");
    let layout_bytes = cas.store().map(&report.product).expect("map layout");
    let layout = LightmapLayout::open(&layout_bytes).expect("open layout");
    assert_eq!(layout.instances().len(), 2);
    verify_layout(cas.store(), &layout, settings);
}

#[test]
fn overlapping_material_coordinates_unwrap_without_overlap() {
    let (mut p, mut u, mut i) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..4 {
        let x0 = k as f32 * 3.0;
        // All four quads share identical overlapping [0, 1]^2 material UVs.
        push_quad(
            &mut p,
            &mut u,
            &mut i,
            [
                [x0, 0., 0.],
                [x0 + 2., 0., 0.],
                [x0 + 2., 0., 2.],
                [x0, 0., 2.],
            ],
            unit_uvs(),
        );
    }
    let (_root, cas, hashes) = cook_meshes(&[("overlap", p, u, i)]);
    let mesh_hash = hashes["overlap"];
    let before_uv_bytes = material_uv_bytes(
        &MeshProduct::open(cas.store().map(&mesh_hash).expect("map")).expect("mesh"),
    );

    let settings = LayoutSettings {
        texels_per_unit: 8.0,
        atlas_limit: 512,
        max_levels: 4,
        padding: 1,
    };
    let request = LayoutRequest {
        settings,
        instances: vec![LayoutInstance {
            id: "overlap".into(),
            mesh: mesh_hash,
            transform: DMat4::IDENTITY.to_cols_array(),
        }],
    };
    let report = request_layout(&cas, &request).expect("request layout");
    let after_uv_bytes = material_uv_bytes(
        &MeshProduct::open(cas.store().map(&mesh_hash).expect("map")).expect("mesh"),
    );
    assert_eq!(after_uv_bytes, before_uv_bytes);

    let layout_bytes = cas.store().map(&report.product).expect("map layout");
    let layout = LightmapLayout::open(&layout_bytes).expect("open layout");
    assert_eq!(layout.charts().len(), 4);
    verify_layout(cas.store(), &layout, settings);
}

#[test]
fn many_small_pieces_each_get_minimum_two_by_two_and_target_density() {
    let (mut p, mut u, mut i) = (Vec::new(), Vec::new(), Vec::new());
    // 36 small 0.25m x 0.25m disconnected pieces (exact 2x2 texels at 8 texels/m) plus 4 tiny
    // 0.08m x 0.08m pieces to prove the 2x2 minimum interior floor.
    for row in 0..6 {
        for col in 0..6 {
            let x = col as f32 * 0.5;
            let z = row as f32 * 0.5;
            push_quad(
                &mut p,
                &mut u,
                &mut i,
                [
                    [x, 0., z],
                    [x + 0.25, 0., z],
                    [x + 0.25, 0., z + 0.25],
                    [x, 0., z + 0.25],
                ],
                unit_uvs(),
            );
        }
    }
    for k in 0..4 {
        let x = k as f32 * 0.5;
        push_quad(
            &mut p,
            &mut u,
            &mut i,
            [
                [x, 0., 4.0],
                [x + 0.08, 0., 4.0],
                [x + 0.08, 0., 4.08],
                [x, 0., 4.08],
            ],
            unit_uvs(),
        );
    }
    let (_root, cas, hashes) = cook_meshes(&[("pieces", p, u, i)]);
    let settings = LayoutSettings {
        texels_per_unit: 8.0,
        atlas_limit: 512,
        max_levels: 4,
        padding: 1,
    };
    let request = LayoutRequest {
        settings,
        instances: vec![LayoutInstance {
            id: "pieces".into(),
            mesh: hashes["pieces"],
            transform: DMat4::IDENTITY.to_cols_array(),
        }],
    };
    let report = request_layout(&cas, &request).expect("request layout");
    let layout_bytes = cas.store().map(&report.product).expect("map layout");
    let layout = LightmapLayout::open(&layout_bytes).expect("open layout");
    assert_eq!(layout.charts().len(), 40);
    verify_layout(cas.store(), &layout, settings);
}

#[test]
fn oversized_scene_spans_multiple_atlases_within_device_limit() {
    let (p, u, i) = square_mesh(4.0);
    let (_root, cas, hashes) = cook_meshes(&[("slab", p, u, i)]);
    let mesh_hash = hashes["slab"];

    let settings = LayoutSettings {
        texels_per_unit: 8.0,
        atlas_limit: 64,
        max_levels: 3,
        padding: 1,
    };
    let instances = (0..6)
        .map(|k| LayoutInstance {
            id: format!("slab_{k}"),
            mesh: mesh_hash,
            transform: DMat4::from_translation(DVec3::new(f64::from(k) * 5.0, 0., 0.))
                .to_cols_array(),
        })
        .collect();
    let request = LayoutRequest {
        settings,
        instances,
    };
    let report = request_layout(&cas, &request).expect("request layout");
    let layout_bytes = cas.store().map(&report.product).expect("map layout");
    let layout = LightmapLayout::open(&layout_bytes).expect("open layout");
    assert!(
        layout.atlases().len() >= 2,
        "expected oversized scene to span multiple atlases, got {}",
        layout.atlases().len()
    );
    verify_layout(cas.store(), &layout, settings);
}

#[test]
fn mip_filter_averages_checkerboard_and_isolates_chart_through_all_levels() {
    // Test both an 8x8 interior square (levels = 2) and a 16x16 interior square (levels = 3),
    // each packed alongside a neighbouring chart in the same atlas.
    for (side, expected_interior, min_levels) in [(1.0_f32, 8_u32, 2_u32), (2.0_f32, 16_u32, 3_u32)]
    {
        let (p, u, i) = square_mesh(side);
        let (_root, cas, hashes) = cook_meshes(&[("tile", p, u, i)]);
        let settings = LayoutSettings {
            texels_per_unit: 8.0,
            atlas_limit: 256,
            max_levels: 4,
            padding: 1,
        };
        let request = LayoutRequest {
            settings,
            instances: vec![
                LayoutInstance {
                    id: "target".into(),
                    mesh: hashes["tile"],
                    transform: DMat4::IDENTITY.to_cols_array(),
                },
                LayoutInstance {
                    id: "neighbour".into(),
                    mesh: hashes["tile"],
                    transform: DMat4::from_translation(DVec3::new(4.0, 0., 0.)).to_cols_array(),
                },
            ],
        };
        let report = request_layout(&cas, &request).expect("request layout");
        let layout_bytes = cas.store().map(&report.product).expect("map layout");
        let layout = LightmapLayout::open(&layout_bytes).expect("open layout");
        verify_layout(cas.store(), &layout, settings);

        assert_eq!(layout.atlases().len(), 1);
        let atlas = layout.atlases()[0];
        let target_chart = layout
            .instances()
            .find(|inst| inst.id == "target")
            .expect("target")
            .charts[0];
        assert_eq!(target_chart.interior[2], expected_interior);
        assert_eq!(target_chart.interior[3], expected_interior);
        assert!(
            target_chart.levels >= min_levels,
            "expected at least {min_levels} levels, got {}",
            target_chart.levels
        );

        let (w, h) = (atlas.width as usize, atlas.height as usize);
        let [ix, iy, iw, ih] = target_chart.interior;

        // 1. Checkerboard of 0 and 1 inside the target chart: every level-1 texel wholly inside
        // the chart reads 0.5 before quantisation.
        let mut checker = vec![0.0_f32; w * h];
        for y in iy..iy + ih {
            for x in ix..ix + iw {
                checker[y as usize * w + x as usize] = if (x + y) % 2 == 0 { 0.0 } else { 1.0 };
            }
        }
        let chain = mip_chain(&layout, 0, 1, &checker).expect("checker mip chain");
        assert!(chain.len() >= 2);
        assert_eq!(chain[1].width, atlas.width / 2);
        assert_eq!(chain[1].height, atlas.height / 2);

        let mut checked = 0_usize;
        for ly in 0..chain[1].height {
            for lx in 0..chain[1].width {
                let x0 = lx * 2;
                let y0 = ly * 2;
                if x0 >= ix && x0 + 2 <= ix + iw && y0 >= iy && y0 + 2 <= iy + ih {
                    let value =
                        chain[1].values[ly as usize * chain[1].width as usize + lx as usize];
                    assert!(
                        (value - 0.5).abs() < 1e-6,
                        "level-1 interior texel ({lx}, {ly}) read {value}, expected 0.5"
                    );
                    checked += 1;
                }
            }
        }
        assert!(
            checked >= 9,
            "expected interior level-1 texels, checked {checked}"
        );

        // 2. Isolation: target chart filled with 1.0, neighbour and background 0.0. Every texel
        // centre inside the target chart stays 1.0 through all declared levels.
        let mut ones = vec![0.0_f32; w * h];
        for y in iy..iy + ih {
            for x in ix..ix + iw {
                ones[y as usize * w + x as usize] = 1.0;
            }
        }
        let chain = mip_chain(&layout, 0, 1, &ones).expect("ones mip chain");
        assert!(chain.len() >= target_chart.levels as usize);
        for level in 0..target_chart.levels {
            let mip = &chain[level as usize];
            let scale = f64::from(1_u32 << level);
            let mut inside_count = 0_usize;
            for ly in 0..mip.height {
                for lx in 0..mip.width {
                    let cx = (f64::from(lx) + 0.5) * scale;
                    let cy = (f64::from(ly) + 0.5) * scale;
                    if cx > f64::from(ix)
                        && cx < f64::from(ix + iw)
                        && cy > f64::from(iy)
                        && cy < f64::from(iy + ih)
                    {
                        let value = mip.values[ly as usize * mip.width as usize + lx as usize];
                        assert!(
                            (value - 1.0).abs() < 1e-6,
                            "level {level} texel ({lx}, {ly}) centre ({cx}, {cy}) read {value}, expected 1.0"
                        );
                        inside_count += 1;
                    }
                }
            }
            assert!(
                inside_count > 0,
                "level {level} had no texel centres inside target chart"
            );
        }
    }
}
