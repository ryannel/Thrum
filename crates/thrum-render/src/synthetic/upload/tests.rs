use super::{
    MAX_PARTIAL_WRITES, PackedInstances, Tables, build_runs, needs_two_sided,
    validate_synthetic_instance,
};
use crate::{abi, error::RenderError};

impl Tables {
    /// One material and no mesh to choose.
    pub(in crate::synthetic) const ONE: Self = Self {
        materials: 1,
        meshes: 0,
    };
}

impl super::InstanceUpload {
    /// Physical row order and its packed rows, for layout witnesses.
    pub(in crate::synthetic) fn physical_rows(&self) -> (&[u32], &[u8]) {
        (&self.physical_to_slot, bytemuck::cast_slice(&self.packed))
    }
}

impl Tables {
    /// One material and no mesh to choose.
    pub(in crate::synthetic) const ONE: Self = Self {
        materials: 1,
        meshes: 0,
    };
}

#[test]
fn changed_slots_form_bounded_contiguous_writes() {
    let runs = |dirty: &[u32]| {
        let mut runs = Vec::new();
        build_runs(dirty, &mut Vec::new(), &mut runs);
        runs
    };
    assert_eq!(runs(&[]), []);
    assert_eq!(runs(&[0, 1, 2, 8]), [0..3, 8..9]);
    let row = |index: usize| u32::try_from(index).expect("small test row");
    // Up to the limit, only the dirty rows are written.
    let scattered: Vec<_> = (0..MAX_PARTIAL_WRITES)
        .map(|index| row(index * 2))
        .collect();
    let exact = runs(&scattered);
    assert_eq!(exact.len(), MAX_PARTIAL_WRITES);
    assert!(exact.iter().all(|run| run.len() == 1));
    // Past it, near rows share a write and the wide gaps between groups stay.
    let grouped: Vec<_> = (0..200)
        .map(|index| row(index / 20 * 1_000 + index % 20 * 3))
        .collect();
    let shared = runs(&grouped);
    assert_eq!(shared.len(), 10);
    assert_eq!(shared[1], 1_000..1_058);
    // Evenly scattered rows have no wide gap to keep: one write covers them.
    let even: Vec<_> = (0..1_500).map(|index| row(index * 6)).collect();
    let one = runs(&even);
    assert_eq!((one.len(), &one[0]), (1, &(0..8_995)));
}

#[test]
fn packed_rows_put_active_slots_first_without_changing_logical_identity() {
    let mut instances: Vec<_> = (0..4)
        .map(|slot| abi::InstanceRecord::identity(slot, 0))
        .collect();
    instances[1].deactivate();
    instances[3].deactivate();
    let packed = PackedInstances::new(&instances, Tables::ONE).unwrap();
    assert_eq!(packed.active_count, 2);
    assert_eq!(packed.physical_to_slot, [0, 2, 1, 3]);
    assert_eq!(packed.slot_to_physical, [0, 2, 1, 3]);
    for (row, &logical) in packed.rows.iter().zip(&packed.physical_to_slot) {
        assert_eq!(
            *row,
            validate_synthetic_instance(&instances[logical as usize], Tables::ONE, logical)
                .unwrap()
        );
    }
}

#[test]
fn reflected_or_degenerate_rows_need_the_two_sided_fallback() {
    let mut instance = abi::InstanceRecord::identity(0, 0);
    assert!(!needs_two_sided(&instance));
    instance.current[0][0] = -1.0;
    assert!(needs_two_sided(&instance));
    instance.current[0][0] = 0.0;
    assert!(needs_two_sided(&instance));
}

#[test]
fn shared_pack_validation_refuses_invalid_updates() {
    let mut instance = abi::InstanceRecord::identity(0, 0);
    assert!(validate_synthetic_instance(&instance, Tables::ONE, 0).is_ok());
    instance.current[3][0] = f32::NAN;
    assert!(matches!(
        validate_synthetic_instance(&instance, Tables::ONE, 0),
        Err(RenderError::InvalidInstanceTransform)
    ));
    instance.current[3][0] = 0.0;
    instance.set_mesh(Some(2));
    assert!(matches!(
        validate_synthetic_instance(&instance, Tables::ONE, 0),
        Err(RenderError::InvalidMeshSlot)
    ));
    let three = Tables {
        meshes: 3,
        ..Tables::ONE
    };
    assert!(validate_synthetic_instance(&instance, three, 0).is_ok());
    instance.set_mesh(None);
    instance.set_material(1);
    assert!(matches!(
        validate_synthetic_instance(&instance, Tables::ONE, 0),
        Err(RenderError::Abi(abi::AbiError::MaterialIndex))
    ));
    let mut duplicate = [
        abi::InstanceRecord::identity(0, 0),
        abi::InstanceRecord::identity(1, 0),
    ];
    duplicate[1].set_logical_slot(0);
    assert!(matches!(
        PackedInstances::new(&duplicate, Tables::ONE),
        Err(RenderError::InvalidInstanceIdentity)
    ));
}
