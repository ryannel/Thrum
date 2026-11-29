use thrum_sim3d::{
    FixedLevel, MeshPlacement, MeshSource, Piece, PieceBuilder, PrimitiveId, RayMode,
};

use crate::{
    cases::{cube, n, v},
    fixed_support::{piece, ray_words},
};

fn posts(builder: &mut PieceBuilder) -> Vec<Piece> {
    [-4, 4]
        .map(|y| piece(builder, 0, cube(v(0, y, 0), n(1))))
        .to_vec()
}

fn gate(builder: &mut PieceBuilder, x: i32) -> Piece {
    piece(builder, 0, cube(v(x, 0, 0), n(1)))
}

#[test]
fn retained_closed_open_and_replaced_gate_match_fresh_recipes() {
    let mut builder = PieceBuilder::default();
    let mut recipe = posts(&mut builder);
    recipe.push(gate(&mut builder, 0));
    let closed = FixedLevel::assemble(&recipe);
    assert_eq!(builder.built(), 3);

    let original_gate = recipe.pop().expect("valid collision fixture");
    let open = FixedLevel::assemble(&recipe);
    assert_eq!(builder.built(), 3);

    recipe.push(gate(&mut builder, 4));
    let moved = FixedLevel::assemble(&recipe);
    assert_eq!(builder.built(), 4);

    let mut fresh_builder = PieceBuilder::default();
    for (level, gate_x) in [(&closed, Some(0)), (&open, None), (&moved, Some(4))] {
        let mut fresh = posts(&mut fresh_builder);
        if let Some(x) = gate_x {
            fresh.push(gate(&mut fresh_builder, x));
        }
        let fresh = FixedLevel::assemble(&fresh);
        let (mut hits, mut fresh_hits) = (Vec::new(), Vec::new());
        for (level, hits) in [(level, &mut hits), (&fresh, &mut fresh_hits)] {
            level
                .ray(v(-6, 0, 0), v(12, 0, 0), 1, RayMode::All, hits)
                .expect("valid collision fixture");
        }
        assert_eq!(
            hits.first().map(|entry| (entry.id, entry.hit.point.x)),
            gate_x.map(|x| (
                PrimitiveId {
                    piece: 2,
                    triangle: None
                },
                n(x - 1)
            ))
        );
        assert!(
            hits.into_iter()
                .map(ray_words)
                .eq(fresh_hits.into_iter().map(ray_words))
        );
    }

    // Restore the retained recipe using its original immutable handles.
    let mut restored = Vec::new();
    recipe[2] = original_gate;
    FixedLevel::assemble(&recipe)
        .ray(v(-6, 0, 0), v(12, 0, 0), 1, RayMode::First, &mut restored)
        .expect("valid collision fixture");
    assert_eq!(restored[0].hit.point, v(-1, 0, 0));
    assert_eq!(builder.built(), 4);
}

#[test]
fn recipe_exceeds_the_sdk_default_without_rebuilding_existing_pieces() {
    let mut builder = PieceBuilder::default();
    let mut recipe: Vec<_> = (0..257).map(|i| gate(&mut builder, 3 * i)).collect();
    let retained = FixedLevel::assemble(&recipe);
    assert_eq!(builder.built(), 257);
    recipe.push(gate(&mut builder, 771));
    let expanded = FixedLevel::assemble(&recipe);
    assert_eq!(builder.built(), 258);

    let mut hits = Vec::new();
    retained
        .ray(
            v(769, 0, 0) + v(1, 0, 0) / n(2),
            v(4, 0, 0),
            1,
            RayMode::First,
            &mut hits,
        )
        .expect("valid collision fixture");
    assert_eq!(hits, []);
    expanded
        .ray(
            v(769, 0, 0) + v(1, 0, 0) / n(2),
            v(4, 0, 0),
            1,
            RayMode::First,
            &mut hits,
        )
        .expect("valid collision fixture");
    assert_eq!(hits.len(), 1);
    assert_eq!(
        hits[0].id,
        PrimitiveId {
            piece: 257,
            triangle: None
        }
    );
    assert_eq!(hits[0].hit.point, v(770, 0, 0));
    assert_eq!(builder.built(), 258);
}

#[test]
fn local_ray_prunes_both_trees() {
    let mut builder = PieceBuilder::default();
    let source = MeshSource::new(
        (0..64)
            .flat_map(|i| [v(0, -1, 8 * i - 1), v(0, 1, 8 * i - 1), v(0, 0, 8 * i + 1)])
            .collect(),
        (0..64).map(|i| [3 * i, 3 * i + 1, 3 * i + 2]).collect(),
    )
    .expect("valid collision fixture");
    let mut pieces = vec![
        builder
            .mesh(0, &source, MeshPlacement::IDENTITY)
            .expect("valid collision fixture"),
    ];
    pieces.extend((1..32).map(|i| gate(&mut builder, 16 * i)));
    let level = FixedLevel::assemble(&pieces);
    let mut hits = Vec::new();
    let counts = level
        .ray(v(-2, 0, 0), v(4, 0, 0), 1, RayMode::First, &mut hits)
        .expect("valid collision fixture");
    assert_eq!(
        hits[0].id,
        PrimitiveId {
            piece: 0,
            triangle: Some(0)
        }
    );
    assert_eq!(counts.pair_tests, 1);
    assert!(counts.boxes_examined < 32, "{counts:?}");
}
