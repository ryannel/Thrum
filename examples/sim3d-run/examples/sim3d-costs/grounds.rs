use serde_json::{Value, json};
use thrum_sim3d::{
    FixedLevel, Heightfield, MeshPlacement, MeshSource, MoveScene, MoveSettings, MoveTarget, Piece,
    PieceBuilder, RayMode, Shape, move_shape,
};

use super::{ASKERS, N, V, n, timed, v, warmed};

struct MeshInput {
    name: &'static str,
    triangles: usize,
}

const MESHES: [MeshInput; 3] = [
    MeshInput {
        name: "rock",
        triangles: 224,
    },
    MeshInput {
        name: "hill",
        triangles: 8_192,
    },
    MeshInput {
        name: "terrain",
        triangles: 61_664,
    },
];

impl MeshInput {
    fn read(&self, load: &impl Fn(&str) -> Vec<u8>) -> (MeshSource, V, V, usize) {
        let description = load(&format!("{}.gltf", self.name));
        let gltf = gltf::Gltf::from_slice(&description).expect("tracked glTF");
        let buffers = gltf.buffers().collect::<Vec<_>>();
        let [buffer] = buffers.as_slice() else {
            panic!("{}: expected one buffer", self.name)
        };
        let expected = format!("{}.bin", self.name);
        assert!(matches!(buffer.source(), gltf::buffer::Source::Uri(uri) if uri == expected));
        let data = load(&expected);
        assert_eq!(buffer.length(), data.len());
        let nodes = gltf.nodes().collect::<Vec<_>>();
        let [node] = nodes.as_slice() else {
            panic!("{}: expected one mesh node", self.name)
        };
        assert_eq!(
            node.transform().matrix(),
            gltf::scene::Transform::Decomposed {
                translation: [0.0; 3],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0; 3],
            }
            .matrix()
        );
        let mesh = node.mesh().expect("one mesh");
        let primitives = mesh.primitives().collect::<Vec<_>>();
        let [primitive] = primitives.as_slice() else {
            panic!("{}: expected one triangle primitive", self.name)
        };
        assert_eq!(primitive.mode(), gltf::mesh::Mode::Triangles);
        let reader = primitive.reader(|buffer| (buffer.index() == 0).then_some(data.as_slice()));
        let corners = reader
            .read_positions()
            .expect("tracked positions")
            .map(|point| {
                let [x, y, z] = point.map(N::literal);
                V::new(x, y, z)
            })
            .collect::<Vec<_>>();
        let indices = reader
            .read_indices()
            .expect("indexed source")
            .into_u32()
            .collect::<Vec<_>>();
        let (triangles, tail) = indices.as_chunks::<3>();
        assert_eq!(tail, [0u32; 0]);
        assert_eq!(
            triangles.len(),
            self.triangles,
            "{} source triangle count",
            self.name
        );
        let mut low = corners[0];
        let mut high = low;
        for p in &corners {
            low = V::new(low.x.min(p.x), low.y.min(p.y), low.z.min(p.z));
            high = V::new(high.x.max(p.x), high.y.max(p.y), high.z.max(p.z));
        }
        let vertices = corners.len();
        (
            MeshSource::new(corners, triangles.to_vec()).expect("cost mesh source"),
            low,
            high,
            vertices,
        )
    }
}

fn starts(level: &FixedLevel, low: V, high: V) -> Vec<V> {
    let mut probes = Vec::new();
    let mut starts = Vec::with_capacity(ASKERS);
    let top = high.y + N::ONE;
    let down = V::new(N::ZERO, low.y - top - N::ONE, N::ZERO);
    let mut ray = |origin| {
        level
            .ray(origin, down, 1, RayMode::First, &mut probes)
            .expect("ground setup ray");
        probes.first().copied()
    };
    let margin = N::ONE / n(32);
    // Screen the footprint with rays before timing. All four corners of the
    // landing patch must lie over the same walkable triangle as its centre.
    for i in 0..65_521 {
        let x = low.x + (high.x - low.x) * n((i * 31_753) % 65_521) / n(65_521);
        let z = low.z + (high.z - low.z) * n((i * 19_439) % 65_521) / n(65_521);
        let origin = V::new(x, top, z);
        if let Some(entry) = ray(origin)
            && entry.hit.normal.y >= n(9) / n(10)
            && [(1, 1), (1, -1), (-1, 1), (-1, -1)]
                .into_iter()
                .all(|(dx, dz)| {
                    ray(origin + v(dx, 0, dz) * margin).is_some_and(|edge| edge.id == entry.id)
                })
        {
            starts.push(V::new(
                x - N::ONE / n(128),
                entry.hit.point.y + N::ONE / n(4),
                z,
            ));
            if starts.len() == ASKERS {
                break;
            }
        }
    }
    assert_eq!(starts.len(), ASKERS, "missing walkable ray samples");
    starts
}

fn measure_moves(rows: &mut Vec<Value>, name: &str, piece: &Piece, low: V, high: V) {
    let level = FixedLevel::assemble(std::slice::from_ref(piece));
    let starts = starts(&level, low, high);
    let scene = MoveScene {
        fixed: Some((&level, 1)),
        indexes: &[],
    };
    let motion = V::new(N::ONE / n(128), -N::ONE / n(2), N::ZERO);
    let radius = N::ONE / n(64);
    let ((pair_tests, supported), ms, allocations) = warmed(|| {
        let mut pair_tests = 0;
        let mut supported = 0;
        for &center in &starts {
            let moved = move_shape(
                Shape::Sphere { center, radius },
                motion,
                motion,
                scene,
                MoveSettings::default(),
            )
            .expect("cost move");
            pair_tests += moved.pair_tests;
            supported += usize::from(moved.resting.floor.is_some_and(
                |floor| matches!(floor.target, MoveTarget::Fixed(id) if id.piece == 0),
            ));
        }
        (pair_tests, supported)
    });
    rows.push(json!({"kind": "moves", "ground": name, "moves": starts.len(), "ms": ms,
                     "allocations": allocations, "pair_tests": pair_tests, "floor_support": supported}));
}

pub(super) fn measure(rows: &mut Vec<Value>, load: &impl Fn(&str) -> Vec<u8>) {
    let mut builder = PieceBuilder::default();
    for mesh in &MESHES {
        let (source, low, high, vertices) = mesh.read(load);
        let (piece, ms) = timed(|| {
            builder
                .mesh(0, &source, MeshPlacement::IDENTITY)
                .expect("build cost mesh")
        });
        rows.push(
            json!({"kind": "mesh_piece", "ground": mesh.name, "triangles": mesh.triangles,
                         "vertices": vertices, "ms": ms}),
        );
        measure_moves(rows, mesh.name, &piece, low, high);
    }
    let low = v(-32, 0, -32);
    let high = v(32, 1, 32);
    let heights = (0..65 * 65).map(|i| n(i % 65) / n(64)).collect();
    let heightfield =
        Heightfield::new(65, 65, N::ONE, low, heights).expect("cost heightfield source");
    let (ground, ms) = timed(|| {
        builder
            .heightfield(0, heightfield)
            .expect("build cost heightfield")
    });
    rows.push(json!({"kind": "heightfield_piece", "ground": "heightfield", "samples_per_side": 65, "ms": ms}));
    measure_moves(rows, "heightfield", &ground, low, high);

    let mut pieces = vec![ground];
    for i in 0..256 {
        pieces.push(
            builder
                .solid_box(0, v(40 + i % 16 * 4, 0, i / 16 * 4), V::AXES)
                .expect("cost box"),
        );
    }
    let (_, ms) = timed(|| FixedLevel::assemble(&pieces));
    rows.push(json!({"kind": "level", "pieces": pieces.len(), "ms": ms}));
}
