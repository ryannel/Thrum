use thrum_core::profile::Number;

use super::{CAPSULE_BANDS, CAPSULE_SEGMENTS, OverlaySolid, SolidVertex, solids};
use crate::batch::tests::v;

fn vertices(list: &[OverlaySolid]) -> Vec<SolidVertex> {
    let payload = solids(list);
    let vertices: Vec<SolidVertex> = bytemuck::pod_collect_to_vec(&payload.bytes);
    assert_eq!(payload.counts[0] as usize, vertices.len());
    vertices
}

#[test]
fn an_oriented_box_is_twelve_triangles_on_its_corners_with_face_normals() {
    // Turned a quarter round y and stretched: half edges along z, y and -x.
    let solid = OverlaySolid::Box {
        center: v(1.0, 2.0, 3.0),
        half_edges: [v(0.0, 0.0, 2.0), v(0.0, 1.0, 0.0), v(-0.5, 0.0, 0.0)],
        colour: [0.2, 0.4, 0.6, 0.1],
    };
    let all = vertices(&[solid]);
    assert_eq!(all.len(), 36);
    for vertex in &all {
        let [x, y, z] = vertex.position;
        let near = |value: f32, expected: f32| (value - expected).abs() < 1e-6;
        assert!(
            near((x - 1.0).abs(), 0.5) && near((y - 2.0).abs(), 1.0) && near((z - 3.0).abs(), 2.0)
        );
        assert_eq!(vertex.colour >> 24, 255, "opaque whatever the alpha");
    }
    for face in all.chunks(6) {
        let normal = face[0].normal;
        assert!(
            face.iter()
                .all(|vertex| vertex.normal.map(f32::to_bits) == normal.map(f32::to_bits))
        );
        let axis = normal
            .iter()
            .position(|value| (value.abs() - 1.0).abs() < 1e-6)
            .expect("an axis normal");
        let side = face[0].position[axis] - [1.0, 2.0, 3.0][axis];
        assert!(
            side * normal[axis] > 0.0,
            "the normal faces out of its face"
        );
    }
}

#[test]
fn an_upright_capsule_stands_on_its_base_and_reaches_its_height() {
    let solid = OverlaySolid::Capsule {
        base: v(4.0, 1.0, -2.0),
        height: Number::literal(1.8),
        radius: Number::literal(0.4),
        colour: [1.0, 1.0, 1.0, 1.0],
    };
    let all = vertices(&[solid]);
    assert_eq!(all.len(), (CAPSULE_BANDS + 1) * CAPSULE_SEGMENTS * 6);
    let lowest = all
        .iter()
        .map(|vertex| vertex.position[1])
        .fold(f32::MAX, f32::min);
    let highest = all
        .iter()
        .map(|vertex| vertex.position[1])
        .fold(f32::MIN, f32::max);
    assert!((lowest - 1.0).abs() < 1e-5 && (highest - 2.8).abs() < 1e-5);
    for vertex in &all {
        let [x, _, z] = vertex.position;
        assert!((x - 4.0).hypot(z + 2.0) <= 0.4 + 1e-5);
        let length = vertex
            .normal
            .iter()
            .map(|value| value * value)
            .sum::<f32>()
            .sqrt();
        assert!((length - 1.0).abs() < 1e-5);
    }
}

#[test]
fn non_finite_or_flat_solids_draw_nothing() {
    let all = vertices(&[
        OverlaySolid::Box {
            center: v(f32::NAN, 0.0, 0.0),
            half_edges: [v(1.0, 0.0, 0.0); 3],
            colour: [1.0; 4],
        },
        OverlaySolid::Capsule {
            base: v(0.0, 0.0, 0.0),
            height: Number::literal(1.0),
            radius: Number::literal(0.0),
            colour: [1.0; 4],
        },
    ]);
    assert_eq!(all.len(), 0);
}
