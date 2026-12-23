use std::sync::Arc;

use super::{LiveRows, MeshRowError, MeshRowGeometry, MeshRowStatus, MeshRows};
use crate::synthetic::mesh_arena::{ArenaLimits, MeshArena, MeshId, MeshRow};
use crate::synthetic::mesh_route::admit_meshes;
use crate::synthetic::{
    SyntheticMesh, SyntheticMeshChoice, SyntheticMeshes, SyntheticScene, SyntheticVertex,
};

const VERTEX: u64 = size_of::<SyntheticVertex>() as u64;
/// The arena's built-in cube rows, which every selection may draw.
const CUBE_VERTICES: u64 = 24;
const CUBE_INDICES: u64 = 72;
/// The binding limit of the browser's portable profile.
const PORTABLE: u64 = 128 << 20;

fn triangle(vertices: usize) -> SyntheticMesh {
    let corners = [[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [0.0, 1.0, 0.0]];
    SyntheticMesh {
        vertices: (0..vertices)
            .map(|index| SyntheticVertex {
                position: corners[index % 3],
                normal: [0.0, 0.0, 1.0],
                uv: [0.0; 2],
                tangent: [1.0, 0.0, 0.0, 1.0],
            })
            .collect(),
        indices: vec![0, 1, 2],
    }
}

/// A live arena admitted by the production route on a device with this binding
/// limit, and the bytes its two buffers are created at.
fn admitted(
    meshes: Vec<SyntheticMesh>,
    device: u64,
    declared: Option<u64>,
) -> (MeshRows, MeshArena, LiveRows, [u64; 2]) {
    let updates = MeshRows::new(meshes.clone());
    let updates = match declared {
        Some(bytes) => updates.with_binding_limit(bytes),
        None => updates,
    };
    let mut scene = SyntheticScene::grid(1).expect("scene");
    scene.meshes = Some(Arc::new(SyntheticMeshes {
        meshes,
        slots: vec![SyntheticMeshChoice::Mesh(0); scene.instances.len()],
        updates: Some(updates.clone()),
    }));
    let (mut arena, _) = admit_meshes(&scene, ArenaLimits::for_binding(device)).expect("admitted");
    let rows = LiveRows::new(updates.clone(), &mut arena);
    let created = arena.extents().2.bytes();
    (updates, arena, rows, created)
}

/// Prepare one publication and take its arena space, as a frame's recording does.
fn publish(
    updates: &MeshRows,
    arena: &MeshArena,
    rows: &mut LiveRows,
    generation: u64,
    changes: Vec<(usize, SyntheticMesh)>,
) -> (bool, Option<MeshRowStatus>) {
    let changes = changes
        .into_iter()
        .map(|(row, mesh)| (row, MeshRowGeometry::new(mesh, PORTABLE).expect("valid")))
        .collect();
    updates.prepare(generation, changes).expect("prepared");
    let admitted = {
        let mut state = updates.state().expect("reader");
        rows.admit(arena, state.pending.as_mut().expect("publication"))
    };
    (admitted, updates.status(generation))
}

#[test]
fn live_reservation_is_twice_the_content_plus_room_to_grow() {
    let (.., created) = admitted(vec![triangle(300), triangle(3)], u64::MAX, None);
    let growth = 16 << 20;
    // Whole vertices: 16 MiB is not a multiple of the 48-byte vertex.
    let vertices = 2 * (CUBE_VERTICES + 303) + growth / VERTEX;
    let indices = 2 * (CUBE_INDICES + 6) * 4 + growth;
    assert_eq!(created, [vertices * VERTEX, indices]);
}

#[test]
fn live_reservation_is_the_declared_capacity() {
    for declared in [48 << 10, 48 << 20] {
        let (.., created) = admitted(vec![triangle(3)], PORTABLE, Some(declared));
        assert_eq!(created, [declared; 2]);
    }
    // The device still bounds a declaration.
    let device = 48 << 20;
    let (.., created) = admitted(vec![triangle(3)], device, Some(device * 2));
    assert_eq!(created, [device; 2]);
}

#[test]
fn live_reservation_stops_at_the_binding_limit() {
    let device = 48 << 10;
    let (.., created) = admitted(vec![triangle(3)], device, None);
    assert_eq!(created, [device; 2]);
}

#[test]
fn live_reservation_refuses_what_does_not_fit_and_keeps_the_old_row() {
    // Room for 64 vertices: the cube, both rows and 34 more.
    let capacity = 64 * VERTEX;
    let (updates, arena, mut rows, _) =
        admitted(vec![triangle(3), triangle(3)], PORTABLE, Some(capacity));
    let ids = [0, 1].map(|row| MeshId::selected(row).expect("row"));
    let ranges = |arena: &MeshArena| -> [MeshRow; 2] { ids.map(|id| *arena.row(id).expect("row")) };
    let old = ranges(&arena);

    // The first row fits; the second doesn't, so the publication takes nothing.
    let changes = vec![(0, triangle(20)), (1, triangle(20))];
    assert_eq!(
        publish(&updates, &arena, &mut rows, 1, changes),
        (
            false,
            Some(MeshRowStatus::Refused {
                row: 1,
                reason: MeshRowError::Capacity
            })
        )
    );
    assert_eq!(ranges(&arena), old);

    // All 34 free vertices are there for the next one.
    assert_eq!(
        publish(&updates, &arena, &mut rows, 2, vec![(1, triangle(34))]),
        (true, Some(MeshRowStatus::Writing))
    );
    assert_eq!(ranges(&arena), old);
}

#[test]
fn a_prepared_scene_keeps_the_places_it_was_prepared_with() {
    let updates = MeshRows::new(vec![triangle(3)]).with_spare_meshes(9);
    let updates = updates.with_spare_meshes(2);
    let scene = SyntheticScene::for_rows(4, Vec::new(), &updates).expect("scene");
    let (mut arena, _) =
        admit_meshes(&scene, ArenaLimits::for_binding(PORTABLE)).expect("admitted");
    let _rows = LiveRows::new(updates.clone(), &mut arena);

    // Any clone of the handle can ask for more, but the arena has its rows.
    let more = updates.clone().with_spare_meshes(9);
    let add = || more.add(MeshRowGeometry::new(triangle(3), PORTABLE).expect("valid"));
    assert_eq!(updates.capacity(), 3);
    assert_eq!([add(), add()], [Ok(1), Ok(2)]);
    assert_eq!(add(), Err(MeshRowError::Capacity));
    assert_eq!(updates.capacity(), 3);
}

#[test]
fn packed_row_vertices_match_the_shader_storage_abi() {
    let shader = crate::shaders::wgsl!("synthetic.wgsl");
    let start = shader
        .find("struct MeshVertex ")
        .expect("arena vertex declaration");
    let end = start + shader[start..].find('}').expect("vertex end") + 1;
    let module = wgpu::naga::front::wgsl::parse_str(&shader[start..end]).expect("shader ABI");
    let (_, ty) = module
        .types
        .iter()
        .find(|(_, ty)| ty.name.as_deref() == Some("MeshVertex"))
        .expect("vertex type");
    let wgpu::naga::TypeInner::Struct { members, span } = &ty.inner else {
        panic!("vertex must be a struct");
    };
    assert_eq!(*span as usize, size_of::<SyntheticVertex>());
    assert_eq!(
        members
            .iter()
            .map(|member| member.offset)
            .collect::<Vec<_>>(),
        [0, 16, 32]
    );
    assert_eq!(std::mem::offset_of!(SyntheticVertex, position), 0);
    assert_eq!(std::mem::offset_of!(SyntheticVertex, normal), 12);
    assert_eq!(std::mem::offset_of!(SyntheticVertex, uv), 24);
    assert_eq!(std::mem::offset_of!(SyntheticVertex, tangent), 32);
}
