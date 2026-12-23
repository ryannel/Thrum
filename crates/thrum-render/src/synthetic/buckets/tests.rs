use super::{
    BucketError, BucketKey, BucketLimits, Buckets, MAX_BUCKETS, PADDING, PipelineClass,
    SEGMENT_ALIGN,
};
use crate::abi::InstanceRecord;
use crate::synthetic::mesh_arena::MeshId;
use crate::synthetic::upload::{InstanceUpload, PackedInstances, Tables};

fn key(mesh: MeshId, class: PipelineClass) -> BucketKey {
    BucketKey { mesh, class }
}

const LIMITS: BucketLimits = BucketLimits {
    max_storage_binding: 128 << 20,
    max_workgroups: 65_535,
};

fn instance(slot: u32, mirror: f32) -> InstanceRecord {
    let mut instance = InstanceRecord::identity(slot, 0);
    instance.current[0][0] = mirror;
    instance
}

#[test]
fn the_determinant_picks_the_pipeline_class() {
    assert_eq!(
        PipelineClass::of(&instance(0, 1.0)),
        PipelineClass::Ordinary
    );
    assert_eq!(
        PipelineClass::of(&instance(0, -1.0)),
        PipelineClass::Mirrored
    );
    assert_eq!(
        PipelineClass::of(&instance(0, 0.0)),
        PipelineClass::TwoSided
    );
    // Tiny but valid scales stay ordinary; the threshold is the upload's.
    assert_eq!(
        PipelineClass::of(&instance(0, 1e-9)),
        PipelineClass::Ordinary
    );
    assert_eq!(
        PipelineClass::of(&instance(0, -1e-13)),
        PipelineClass::TwoSided
    );
}

#[test]
fn segments_are_aligned_ordered_and_padded() {
    let slots = 600_u32;
    let mut buckets = Buckets::new(2, 2, slots as usize, LIMITS).expect("admitted");
    // Nothing active: no draws, and one padded step for the dispatch.
    let identity: Vec<u32> = (0..slots).collect();
    buckets.layout(&identity).expect("layout");
    assert_eq!(buckets.segments(), []);
    assert_eq!(buckets.members(), [PADDING; SEGMENT_ALIGN as usize]);
    // 300 ordinary cubes, 1 mirrored cube, no reversed cubes; the rest inactive.
    for slot in 0..300 {
        buckets
            .set(slot * 2, Some(key(MeshId::CUBE, PipelineClass::Ordinary)))
            .expect("known");
    }
    buckets
        .set(7, Some(key(MeshId::CUBE, PipelineClass::Mirrored)))
        .expect("known");
    buckets.layout(&identity).expect("layout");
    let segments = buckets.segments();
    assert_eq!(
        segments
            .iter()
            .map(|s| (s.key, s.start, s.len, s.capacity))
            .collect::<Vec<_>>(),
        [
            (key(MeshId::CUBE, PipelineClass::Ordinary), 0, 300, 512),
            (key(MeshId::CUBE, PipelineClass::Mirrored), 512, 1, 256),
        ],
        "a bucket nobody is in takes no place"
    );
    let members = buckets.members();
    assert_eq!(members.len(), 768);
    for segment in segments {
        assert_eq!(segment.start % SEGMENT_ALIGN, 0);
        let (start, len) = (segment.start as usize, segment.len as usize);
        let end = start + segment.capacity as usize;
        assert!(members[start + len..end].iter().all(|&m| m == PADDING));
        assert!(members[start..start + len].iter().all(|&m| m != PADDING));
        // Logical-slot order within the bucket.
        assert!(members[start..start + len].windows(2).all(|w| w[0] < w[1]));
    }
    assert_eq!(members[512], 7);
    // A row takes another mesh: only then does that mesh get a bucket.
    buckets
        .set(7, Some(key(MeshId::CUBE_REVERSED, PipelineClass::Ordinary)))
        .expect("known");
    assert_eq!(buckets.layout(&identity), Ok(true));
    assert_eq!(
        buckets.segments()[1].key,
        key(MeshId::CUBE_REVERSED, PipelineClass::Ordinary)
    );
    assert_eq!(buckets.members()[512], 7);
}

#[test]
fn unknown_keys_are_refused_and_leave_the_slot() {
    let mut buckets = Buckets::new(1, 1, 4, LIMITS).expect("admitted");
    buckets
        .set(1, Some(key(MeshId::CUBE, PipelineClass::Ordinary)))
        .expect("known");
    assert_eq!(
        buckets.set(1, Some(key(MeshId::CUBE_REVERSED, PipelineClass::Ordinary))),
        Err(BucketError::UnknownBucket)
    );
    assert_eq!(buckets.set(9, None), Err(BucketError::Capacity));
    buckets.layout(&[0, 1, 2, 3]).expect("layout");
    assert_eq!(buckets.segments()[0].len, 1);
    assert_eq!(buckets.members()[0], 1);
}

#[test]
fn members_follow_upload_activity_churn() {
    let Some(crate::test_device::Opened { device, queue, .. }) = crate::test_device::open(
        "members_follow_upload_activity_churn",
        None,
        crate::capabilities::DeviceProfile::Portable,
        &crate::synthetic::tests::support::NO_FEATURES,
    ) else {
        return;
    };
    let count = 96_u32;
    let mesh_of = |slot: u32| {
        if slot.is_multiple_of(3) {
            MeshId::CUBE_REVERSED
        } else {
            MeshId::CUBE
        }
    };
    let mut instances: Vec<_> = (0..count)
        .map(|slot| instance(slot, if slot % 5 == 0 { -1.0 } else { 1.0 }))
        .collect();
    for slot in (0..count).step_by(4) {
        instances[slot as usize].deactivate();
    }
    let mut buckets = Buckets::new(2, 2, count as usize, LIMITS).expect("admitted");
    let packed = PackedInstances::new(&instances, Tables::ONE).expect("pack");
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("bucket test instances"),
        size: u64::from(count) * crate::abi::INSTANCE_BYTES as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut upload = InstanceUpload::new(buffer, packed, &instances, Tables::ONE, count);
    for frame in 0..5_u32 {
        if frame > 0 {
            let changed: Vec<u32> = (0..count).filter(|s| (s + frame) % 3 == 0).collect();
            for &slot in &changed {
                let instance = &mut instances[slot as usize];
                instance.set_generation(u32::from(!instance.is_active()));
            }
            upload
                .replace(&queue, &instances, &changed, None, |_, _| false)
                .expect("replace");
        }
        for (slot, instance) in (0..count).zip(&instances) {
            let key = instance
                .is_active()
                .then(|| key(mesh_of(slot), PipelineClass::of(instance)));
            buckets.set(slot, key).expect("known");
        }
        let (physical_to_slot, _) = upload.physical_rows();
        let mut slot_to_physical = vec![0; count as usize];
        for (physical, &slot) in (0..count).zip(physical_to_slot) {
            slot_to_physical[slot as usize] = physical;
        }
        buckets.layout(&slot_to_physical).expect("layout");
        // Every active slot appears exactly once, in its own bucket, as its
        // current physical row, and every member is an active row.
        let mut seen = vec![false; count as usize];
        let active = upload.active_count();
        for segment in buckets.segments() {
            let start = segment.start as usize;
            for &physical in &buckets.members()[start..start + segment.len as usize] {
                assert!(physical < active, "frame {frame}: inactive row {physical}");
                let slot = physical_to_slot[physical as usize];
                let instance = &instances[slot as usize];
                assert_eq!(segment.key.mesh, mesh_of(slot));
                assert_eq!(segment.key.class, PipelineClass::of(instance));
                assert!(!std::mem::replace(&mut seen[slot as usize], true));
            }
        }
        for (slot, instance) in instances.iter().enumerate() {
            assert_eq!(
                seen[slot],
                instance.is_active(),
                "frame {frame} slot {slot}"
            );
        }
    }
}

#[test]
fn admission_bounds_buckets_ranges_and_device_limits() {
    let refusal = |rows, slots, limits| Buckets::new(rows + 2, rows, slots, limits).err();
    assert_eq!(refusal(0, 4, LIMITS), Some(BucketError::BucketCount));
    // A thousand meshes fit in every class at once; four slots never need more
    // than four buckets, however many meshes they choose among.
    assert_eq!(refusal(MAX_BUCKETS / 3, 10_000, LIMITS), None);
    assert_eq!(
        refusal(MAX_BUCKETS / 3 + 1, 10_000, LIMITS),
        Some(BucketError::BucketCount)
    );
    assert_eq!(refusal(MAX_BUCKETS, 4, LIMITS), None);
    // 1,000 slots of one mesh need at most 1,768 members (7,072 bytes) and
    // 6 workgroups of scratch (216 bytes).
    let tight = |bytes, groups| BucketLimits {
        max_storage_binding: bytes,
        max_workgroups: groups,
    };
    assert_eq!(refusal(1, 1_000, tight(7_072, 6)), None);
    // WebGPU's defaults admit the field's 100,513 slots over 50 meshes.
    let web = BucketLimits::of(&wgpu::Limits::default());
    assert_eq!(refusal(50, 100_513, web), None);
    assert_eq!(
        refusal(1, 1_000, tight(7_068, 6)),
        Some(BucketError::StorageLimit)
    );
    assert_eq!(
        refusal(1, 1_000, tight(7_072, 5)),
        Some(BucketError::DispatchLimit)
    );
    // The shader's table fits the smallest uniform binding WebGPU allows.
    assert!(
        size_of::<crate::records::Buckets>() as u64
            <= wgpu::Limits::default().max_uniform_buffer_binding_size
    );
}

#[test]
fn a_bad_mapping_leaves_the_live_layout_and_an_unchanged_one_is_reused() {
    let ordinary = key(MeshId::CUBE, PipelineClass::Ordinary);
    let mut buckets = Buckets::new(1, 1, 4, LIMITS).expect("admitted");
    for slot in 0..4 {
        buckets.set(slot, Some(ordinary)).expect("known");
    }
    assert_eq!(buckets.layout(&[3, 2, 1, 0]), Ok(true));
    let live = buckets.members().to_vec();
    assert_eq!(live[..4], [3, 2, 1, 0]);
    assert_eq!(buckets.layout(&[0, 1, 2]), Err(BucketError::Mapping));
    assert_eq!(buckets.layout(&[0, 1, 2, 4]), Err(BucketError::Mapping));
    assert_eq!(buckets.members(), live);
    // Same keys and mapping: nothing is rebuilt.
    assert_eq!(buckets.layout(&[3, 2, 1, 0]), Ok(false));
    // A new physical order, or a changed key, is.
    assert_eq!(buckets.layout(&[0, 1, 2, 3]), Ok(true));
    buckets.set(2, Some(ordinary)).expect("known");
    assert_eq!(
        buckets.layout(&[0, 1, 2, 3]),
        Ok(false),
        "same key is no change"
    );
    buckets.set(2, None).expect("known");
    assert_eq!(buckets.layout(&[0, 1, 2, 3]), Ok(true));
    assert_eq!(buckets.segments()[0].len, 3);
}
