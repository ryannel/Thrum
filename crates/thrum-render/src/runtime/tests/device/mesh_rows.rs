use super::*;
use crate::abi::MaterialRecord;
use crate::extract::RenderRow;
use crate::synthetic::{
    PictureRows, SyntheticMesh, SyntheticMeshChoice, SyntheticMeshes, SyntheticVertex,
    mesh_rows::{MeshRowError, MeshRowGeometry, MeshRowStatus, MeshRows},
};

fn triangle(scale: f32) -> SyntheticMesh {
    SyntheticMesh {
        vertices: [
            [-scale, -scale, 0.0],
            [scale, -scale, 0.0],
            [0.0, scale, 0.0],
        ]
        .map(|position| SyntheticVertex {
            position,
            normal: [0.0, 0.0, 1.0],
            uv: [0.0; 2],
            tangent: [1.0, 0.0, 0.0, 1.0],
        })
        .to_vec(),
        indices: vec![0, 1, 2],
    }
}

async fn row_host(
    caps: &DeviceCapabilities,
    queue: &wgpu::Queue,
    extent: [u32; 2],
    mesh: SyntheticMesh,
) -> (Host, MeshRows) {
    let updates = MeshRows::new(vec![mesh.clone()]);
    let mut scene = SyntheticScene::grid(1).expect("scene");
    scene.sun_shadows = true;
    scene.camera_culling = CullMode::Occlusion;
    scene.meshes = Some(Arc::new(SyntheticMeshes {
        meshes: vec![mesh],
        slots: vec![SyntheticMeshChoice::Mesh(0); scene.instances.len()],
        updates: Some(updates.clone()),
    }));
    let source = SourceTick {
        epoch: 5,
        tick: 0,
        timeline: 3,
    };
    let host = FrameHost::new(
        caps,
        queue,
        FrameConfig {
            render_extent: extent,
            surface: Some(SurfaceProfile {
                extent,
                ..surface()
            }),
        },
        StaticWorld {
            authority: source,
            publication: source,
        },
        Policy::default(),
        scene,
        0.125,
    )
    .await
    .expect("row host");
    (host, updates)
}

#[test]
fn detached_extent_keeps_ready_rows_and_commits_after_candidate_preparation() {
    let Some(crate::test_device::Opened {
        gpu, device, queue, ..
    }) = crate::test_device::open(
        "extent row inheritance",
        Some(wgpu::Backend::Metal),
        crate::capabilities::DeviceProfile::Portable,
        &crate::capabilities::DeviceRestriction::default(),
    )
    else {
        return;
    };
    let caps = DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    pollster::block_on(async {
        for committed in [false, true] {
            let (mut live, rows) = row_host(&caps, &queue, [64, 64], triangle(0.2)).await;
            let old = live.capture_pixels().expect("old");
            // Prepare against the old geometry, then keep the active host usable.
            let mut candidate = live
                .visual_prepare_inputs()
                .prepare_extent(
                    [96, 48],
                    surface(),
                    FrameLighting::Diagnostic(SyntheticLight::default()),
                    0.125,
                )
                .await
                .expect("detached extent");
            rows.prepare(
                1,
                vec![(0, MeshRowGeometry::new(triangle(0.8), 128 << 20).unwrap())],
            )
            .unwrap();
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            while rows.status(1) != Some(MeshRowStatus::Ready) {
                assert_eq!(live.capture_pixels().expect("write"), old);
                assert!(
                    std::time::Instant::now() < deadline,
                    "row write did not finish"
                );
            }
            assert!(rows.offer(1));
            if committed {
                assert_ne!(live.capture_pixels().expect("commit"), old);
                assert_eq!(rows.status(1), Some(MeshRowStatus::Committed));
            }
            let submitted = rows.report().submitted_bytes;
            assert!(live.publish_visual(&mut candidate).expect("publish extent"));
            let (mut fresh, _) = row_host(&caps, &queue, [96, 48], triangle(0.8)).await;
            let expected = fresh.capture_pixels().expect("fresh extent");
            assert_eq!(live.capture_pixels().expect("inherited extent"), expected);
            assert_eq!(live.capture_pixels().expect("following extent"), expected);
            assert_eq!(rows.status(1), Some(MeshRowStatus::Committed));
            assert_eq!(
                rows.report().submitted_bytes,
                submitted,
                "extent publication rewrote geometry"
            );
        }
        a_running_scene_draws_what_a_prepared_one_does(&caps, &queue).await;
    });
}

/// A game that changes its materials and places a row for each picture.
#[derive(Default)]
struct LiveSource {
    materials: Vec<(usize, MaterialRecord)>,
    row: Option<RenderRow>,
}

impl SceneSource<SourceTick> for LiveSource {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |sink| {
            sink.push(0, 1, 7, [-0.4, 0.0, 0.0], 0);
        })
    }

    fn frame(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
        lighting: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Policy::default().frame(source, alpha, extent, lighting)
    }

    fn sample_materials(&self, _: SourceTick, _: f32, materials: &mut [MaterialRecord]) {
        for &(row, material) in &self.materials {
            materials[row] = material;
        }
    }

    fn sample_rows(&self, _: SourceTick, _: f32, rows: &mut PictureRows<'_>) {
        if let Some(row) = self.row {
            assert!(rows.place(row));
        }
    }
}

async fn live_host(
    caps: &DeviceCapabilities,
    queue: &wgpu::Queue,
    meshes: Vec<SyntheticMesh>,
    source: LiveSource,
) -> (FrameHost<StaticWorld, LiveSource>, MeshRows) {
    let spare = 3 - meshes.len();
    let updates = MeshRows::new(meshes)
        .with_spare_meshes(spare)
        .with_shelf(1, 40_000, 3);
    let materials = vec![MaterialRecord::default()];
    let mut scene = SyntheticScene::for_rows(2, materials, &updates).expect("scene");
    scene.reserve_materials(1);
    scene.sun_shadows = true;
    scene.camera_culling = CullMode::Occlusion;
    let tick = SourceTick {
        epoch: 5,
        tick: 0,
        timeline: 3,
    };
    let host = FrameHost::new(
        caps,
        queue,
        FrameConfig::offscreen([64, 64]),
        StaticWorld {
            authority: tick,
            publication: tick,
        },
        source,
        scene,
        0.125,
    )
    .await
    .expect("live host");
    (host, updates)
}

/// Meshes, materials and a picture's own row that arrive while the game runs
/// draw exactly as they do in a scene prepared with all of them.
async fn a_running_scene_draws_what_a_prepared_one_does(
    caps: &DeviceCapabilities,
    queue: &wgpu::Queue,
) {
    // The second mesh is larger than one frame may write.
    let mut dense = triangle(0.5);
    let corners = dense.vertices.clone();
    dense.vertices.extend(corners.iter().cycle().take(30_000));
    let [small, wide] = [triangle(0.2), triangle(0.35)];
    let glow = MaterialRecord {
        base_rgba: [0.1, 0.2, 0.3, 1.0],
        emissive_cutoff: [0.5, 0.1, 0.0, 0.0],
        ..MaterialRecord::default()
    };
    let row = |mesh| RenderRow::new(1, 1, 8, [0.5, 0.1, 0.2], 1).with_mesh(mesh);
    let (mut live, meshes) =
        live_host(caps, queue, vec![small.clone()], LiveSource::default()).await;
    let alone = live.capture_pixels().expect("before");
    for (index, mesh) in [(1, wide.clone()), (2, dense.clone())] {
        let geometry = MeshRowGeometry::new(mesh, 128 << 20).expect("geometry");
        assert_eq!(meshes.add(geometry), Ok(index));
        let source = live.continuous_source_mut();
        source.materials = vec![(1, glow)];
        source.row = Some(row(index));
        let mut captures = 1;
        let mut drawn = live.capture_pixels().expect("live");
        while meshes.mesh_status(index) != Some(MeshRowStatus::Committed) {
            assert_eq!(drawn, alone, "a mesh on its way draws nothing");
            captures += 1;
            assert!(captures < 10, "the mesh arrives");
            drawn = live.capture_pixels().expect("live");
        }
        assert_eq!(captures, index, "one frame for each MiB");
        assert!(meshes.report().max_write_bytes <= crate::synthetic::mesh_rows::ROW_WRITE_BYTES);
        let (mut whole, _) = live_host(
            caps,
            queue,
            vec![small.clone(), wide.clone(), dense.clone()],
            LiveSource {
                materials: vec![(1, glow)],
                row: Some(row(index)),
            },
        )
        .await;
        assert_ne!(drawn, alone);
        assert_eq!(
            drawn,
            whole.capture_pixels().expect("prepared"),
            "mesh {index}"
        );
    }
    // A mesh on the shelf is whole in the next picture, however large, and the one after it in
    // its place is drawn as if the first had never been.
    for mesh in [dense, wide.clone()] {
        let geometry = MeshRowGeometry::new(mesh.clone(), 128 << 20).expect("geometry");
        assert_eq!(meshes.shelve(&geometry), Ok(3));
        assert_eq!(meshes.shelve(&geometry), Err(MeshRowError::Capacity));
        live.continuous_source_mut().row = Some(row(3));
        let (mut whole, _) = live_host(
            caps,
            queue,
            vec![small.clone(), mesh],
            LiveSource {
                materials: vec![(1, glow)],
                row: Some(row(1)),
            },
        )
        .await;
        assert_eq!(
            live.capture_pixels().expect("shelved"),
            whole.capture_pixels().expect("prepared")
        );
        meshes.unshelve(3);
    }
    live.continuous_source_mut().row = Some(row(2));
    // The places are the prepared scene's: asking a clone for more adds none,
    // and the scene draws on.
    let before = live.capture_pixels().expect("before the late request");
    let late = MeshRowGeometry::new(wide, 128 << 20).expect("geometry");
    assert_eq!(
        meshes.clone().with_spare_meshes(4).add(late),
        Err(MeshRowError::Capacity)
    );
    assert_eq!(live.capture_pixels().expect("after it"), before);
    // A material no shader here can draw is put back, and the row let go.
    let broken = MaterialRecord {
        base_rgba: [f32::NAN; 4],
        ..glow
    };
    let before = live.capture_pixels().expect("before the broken material");
    live.continuous_source_mut().materials = vec![(1, broken)];
    assert_eq!(live.capture_pixels().expect("broken material"), before);
    live.continuous_source_mut().row = None;
    assert_eq!(live.capture_pixels().expect("released"), alone);
}
