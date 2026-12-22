use super::*;
use crate::capabilities::DeviceProfile;
use crate::synthetic::{
    SyntheticMesh, SyntheticMeshChoice, SyntheticMeshes, SyntheticVertex,
    mesh_rows::{MeshRowGeometry, MeshRowStatus, MeshRows},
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
    declared: Option<u64>,
) -> (Host, MeshRows) {
    let updates = MeshRows::new(vec![mesh.clone()]);
    let updates = match declared {
        Some(bytes) => updates.with_binding_limit(bytes),
        None => updates,
    };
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
fn live_reservation_follows_content_and_a_detached_extent_keeps_ready_rows() {
    // Adapter limits are what the default profile asks for, so only a device shows them.
    check_reservation(DeviceProfile::Native, None);
    check_reservation(DeviceProfile::Portable, None);
    check_reservation(DeviceProfile::Portable, Some(48 << 10));
    detached_extent_keeps_ready_rows();
}

/// The reported reservation is the size of the buffers created, and follows the
/// content or the declaration, never this profile's binding limit.
fn check_reservation(profile: DeviceProfile, declared: Option<u64>) {
    let Some(crate::test_device::Opened {
        queue,
        capabilities,
        ..
    }) = crate::test_device::open(
        "live reservation",
        Some(wgpu::Backend::Metal),
        profile,
        &crate::capabilities::DeviceRestriction::default(),
    )
    else {
        return;
    };
    pollster::block_on(async {
        let (mut live, rows) =
            row_host(&capabilities, &queue, [64, 64], triangle(0.2), declared).await;
        live.capture_pixels().expect("frame");
        let created = live
            .prepared
            .three_d()
            .and_then(crate::synthetic::PreparedSynthetic::mesh_buffer_bytes)
            .expect("live arena");
        let reserved = rows.report().reserved_bytes;
        eprintln!("{profile:?}, declared {declared:?}: created {created:?}, reported {reserved}");
        assert_eq!(reserved, created.iter().sum::<u64>());
        assert!(reserved < 64 << 20, "{profile:?} reserved {reserved} bytes");
        if let Some(declared) = declared {
            assert_eq!(created, [declared; 2]);
        }
    });
}

fn detached_extent_keeps_ready_rows() {
    let Some(crate::test_device::Opened {
        gpu, device, queue, ..
    }) = crate::test_device::open(
        "extent row inheritance",
        Some(wgpu::Backend::Metal),
        DeviceProfile::Portable,
        &crate::capabilities::DeviceRestriction::default(),
    )
    else {
        return;
    };
    let caps = DeviceCapabilities::capture(&gpu.adapter, &device, 1);
    pollster::block_on(async {
        for committed in [false, true] {
            let (mut live, rows) = row_host(&caps, &queue, [64, 64], triangle(0.2), None).await;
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
            let (mut fresh, _) = row_host(&caps, &queue, [96, 48], triangle(0.8), None).await;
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
    });
}
