//! A cooked cloth opens as it was written, and one with a hole in it is refused.
use thrum_asset::animation::{
    ClothHeld, ClothLength, ClothLevel, ClothLimb, ClothNet, ClothParts, ClothRig, ClothShare,
    pack_name,
};
use thrum_asset::{AssetError, ProductBytes};

/// A square of two faces that hangs from its first two corners.
fn square() -> ClothParts {
    let length = |a, b| ClothLength {
        points: [a, b],
        rest: 1.0,
    };
    let held = |point| ClothHeld {
        point,
        joints: [0; 4],
        weights: [1.0, 0.0, 0.0, 0.0],
        places: [[0.0; 3]; 4],
    };
    let share = |point| ClothShare {
        points: [point; 4],
        weights: [u16::MAX, 0, 0, 0],
    };
    let net = ClothNet {
        points: 4,
        threads: vec![
            length(0, 1),
            length(0, 2),
            length(1, 3),
            length(2, 3),
            length(1, 2),
        ],
        bends: vec![length(0, 3)],
        leashes: vec![length(2, 0), length(3, 1)],
        faces: vec![[0, 1, 2], [1, 3, 2]],
        shares: (0..4).map(share).collect(),
    };
    ClothParts {
        name: "Cloak".to_owned(),
        fabric: "WOOL".to_owned(),
        reach: 0.02,
        scale: 1.0,
        submeshes: vec![1],
        limbs: vec![ClothLimb {
            name: pack_name("chest").expect("a short name"),
            joint: 0,
            ends: [[0.0; 3], [0.0, 1.0, 0.0]],
            radii: [0.1, 0.2],
        }],
        rest: vec![[0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [0.0; 3], [1.0, 0.0, 0.0]],
        vertices: vec![0, 1, 2, 3],
        held: vec![held(0), held(1)],
        room: vec![0.0; 4],
        nets: [net.clone(), net],
        shapes: vec![[0.0; 3]; 8],
        gaits: vec!["Idle".to_owned(), "Walk".to_owned()],
        ..ClothParts::default()
    }
}

fn open(parts: &ClothParts) -> Result<ClothRig, AssetError> {
    ClothRig::open(ProductBytes::copy_from(&ClothRig::encode(parts)))
}

#[test]
fn a_cloth_opens_as_it_was_written() {
    let parts = square();
    let rig = open(&parts).expect("a whole cloth");
    assert!(rig.swings());
    assert_eq!((rig.name(), rig.fabric()), ("Cloak", "WOOL"));
    assert_eq!(rig.limbs()[0].name(), "chest");
    assert_eq!(rig.gaits().collect::<Vec<_>>(), ["Idle", "Walk"]);
    assert_eq!(rig.faces(ClothLevel::Full), parts.nets[1].faces);
    assert_eq!(rig.threads(ClothLevel::Coarse), parts.nets[0].threads);
}

#[test]
fn a_part_without_points_follows_the_bones() {
    let parts = ClothParts {
        name: "Cape".to_owned(),
        submeshes: vec![0],
        ..ClothParts::default()
    };
    assert!(!open(&parts).expect("a part left to the bones").swings());
}

#[test]
fn a_cloth_with_a_hole_in_it_is_refused() {
    type Spoil = fn(&mut ClothParts);
    let spoils: [(&str, Spoil); 16] = [
        ("a point that no net has", |parts| {
            parts.nets[1].threads[0].points[1] = 4;
        }),
        ("a leash of no length", |parts| {
            parts.nets[0].leashes[0].rest = 0.0;
        }),
        ("a face of a missing point", |parts| {
            parts.nets[0].faces[0][2] = 9;
        }),
        ("a share of a missing point", |parts| {
            parts.nets[1].shares[0].points[3] = 4;
        }),
        ("shares under one", |parts| {
            parts.nets[1].shares[0].weights[0] = 9;
        }),
        ("fewer shares in one net", |parts| {
            parts.nets[0].shares.truncate(3);
        }),
        ("a coarse net with more points", |parts| {
            parts.nets[1].points = 3;
        }),
        ("nothing held", |parts| parts.held.clear()),
        ("held points out of order", |parts| parts.held.reverse()),
        ("a held point carried twice over", |parts| {
            parts.held[0].weights[1] = 1.0;
        }),
        ("a limb of no joint", |parts| parts.limbs[0].joint = 4_096),
        ("a limb of no thickness", |parts| {
            parts.limbs[0].radii[0] = f32::NAN;
        }),
        ("no room for a point", |parts| parts.room.truncate(3)),
        ("a point nowhere", |parts| parts.rest[0][0] = f32::INFINITY),
        ("a gait without its shape", |parts| parts.shapes.truncate(4)),
        ("a drawn vertex that is none", |parts| parts.vertices[0] = 4),
    ];
    for (what, spoil) in spoils {
        let mut parts = square();
        spoil(&mut parts);
        assert!(
            matches!(open(&parts), Err(AssetError::Malformed(_))),
            "{what}"
        );
    }
}
