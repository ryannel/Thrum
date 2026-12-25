//! Pictures of fields that ask for as much grass as there can be, and of what stands in them.
use thrum_land_gpu::{GrassLook, Piece, PieceShape};
use thrum_render::extract::RenderRow;

use crate::{
    drawn_gpu::{Stage, changed},
    grass_gpu::{MEADOW, field, sun},
};

const HAY: GrassLook = GrassLook {
    height: 2.5,
    ..MEADOW
};

fn flowering(flowers: f32) -> GrassLook {
    GrassLook {
        flowers,
        petals: [0.85, 0.05, 0.80],
        ..MEADOW
    }
}

#[test]
fn a_full_field_is_the_same_in_every_picture() {
    let Some(mut stage) = Stage::of("full fields", [1_280, 720], field(MEADOW)) else {
        return;
    };
    stage.feed.wait(true);
    stage.light(sun(50.0, 120.0));
    let man_high = GrassLook {
        height: 0.9,
        ..MEADOW
    };
    for grass in [flowering(8.0), flowering(60.0), man_high, HAY] {
        stage.feed.show(Some(field(grass)));
        let mut runs = || stage.picture([0.0, 1.7, 6.0], [0.0, 0.9, -8.0]);
        let first = runs();
        for _ in 0..3 {
            let (tall, flowers) = (grass.height, grass.flowers);
            let other = changed(&first, &runs(), 0);
            assert_eq!(
                other, 0,
                "pixels of grass {tall} m tall with {flowers} flowers"
            );
        }
    }
}

#[test]
fn flowers_stand_on_every_piece_of_a_field_that_has_them() {
    const WIDE: usize = 640;
    let Some(mut stage) = Stage::of("flowers from above", [640, 360], field(MEADOW)) else {
        return;
    };
    stage.feed.wait(true);
    stage.light(sun(50.0, 120.0));
    let [few, many] = [8.0, 60.0].map(|flowers| {
        stage.feed.show(Some(field(flowering(flowers))));
        let picture = stage.picture([0.0, 40.0, 0.0], [0.0, 0.0, -30.0]);
        let mut found = [[0_u32; 8]; 5];
        for (at, [r, g, b, _]) in picture.as_chunks::<4>().0.iter().enumerate() {
            if r.min(b) > g {
                found[at / WIDE / 72][at % WIDE / 80] += 1;
            }
        }
        let found = found.as_flattened();
        let least = *found.iter().min().expect("some");
        let mean = found.iter().sum::<u32>() / 40;
        assert!(
            least > mean / 4,
            "{flowers}: {least} of {mean} in {found:?}"
        );
        mean
    });
    assert!(few >= 10 && many > 4 * few, "{few} and {many} pixels");
}

#[test]
fn tall_grass_stands_round_who_walks_through_it_and_looks_up() {
    let bare = GrassLook { thick: 0.0, ..HAY };
    let Some(mut stage) = Stage::of("in tall grass", [320, 180], field(bare)) else {
        return;
    };
    stage.feed.wait(true);
    stage.light(sun(50.0, 120.0));
    // Neither view shows any ground, so all but the sky is blades that stand on ground out of view.
    for up in [0.51, 0.75] {
        let view = |z: f32| ([0.3, 1.7, z], [0.3, 1.7 + 10.0 * up, z - 10.0]);
        stage.feed.show(Some(field(bare)));
        let sky = stage.picture(view(3.4).0, view(3.4).1);
        stage.feed.show(Some(field(HAY)));
        // Over a line where two patches meet.
        let mut before: Option<usize> = None;
        for step in 0_u8..30 {
            let (eye, target) = view(3.4 - 0.04 * f32::from(step));
            let grass = changed(&stage.picture(eye, target), &sky, 0);
            assert!(grass > 320 * 180 / 4, "{grass} pixels, looking {up} up");
            if let Some(before) = before {
                let more = grass.abs_diff(before);
                assert!(more < 320 * 180 / 12, "{more} pixels came or went");
            }
            before = Some(grass);
        }
    }
}

/// A slab with its foot so high over the middle of the field, for the picture and for the grass.
fn slab(foot: f32) -> (RenderRow, Piece) {
    let half = [3.0, 0.1, 3.0];
    let middle = [0.0, foot + half[1], 0.0];
    let row = RenderRow::new(0, 1, 1, middle.map(f64::from), 0);
    let piece = Piece {
        middle,
        half,
        axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        shape: PieceShape::Box,
    };
    (row.with_turn([0.0, 0.0, 0.0, 1.0], half), piece)
}

#[test]
fn no_blade_comes_up_through_a_floor() {
    const WIDE: usize = 320;
    let (row, floor) = slab(0.0);
    let bare = GrassLook {
        thick: 0.0,
        ..MEADOW
    };
    let opened = Stage::among("a floor", [320, 180], field(MEADOW), vec![row]);
    let Some(mut stage) = opened else {
        return;
    };
    stage.feed.wait(true);
    stage.light(sun(50.0, 120.0));
    // Pixels of the middle of the floor that are not as they are where nothing grows.
    let over = |stage: &mut Stage| {
        let mut runs = |grass| {
            stage.feed.show(Some(field(grass)));
            stage.picture([0.0, 8.0, 0.0], [0.0, 0.0, -0.1])
        };
        let (grown, bare) = (runs(MEADOW), runs(bare));
        let rows = grown.as_chunks::<{ 4 * WIDE }>().0.iter();
        rows.zip(bare.as_chunks::<{ 4 * WIDE }>().0)
            .skip(40)
            .take(100)
            .map(|(grown, bare)| changed(&grown[440..840], &bare[440..840], 3))
            .sum::<usize>()
    };
    assert!(
        over(&mut stage) > 1_000,
        "blades that nobody told of the floor"
    );
    stage.feed.build([floor].into());
    assert_eq!(over(&mut stage), 0, "pixels of blades on the floor");
    // What hangs three metres up takes nothing from the grass under it.
    let mut under = |pieces: &[Piece]| {
        stage.feed.show(Some(field(MEADOW)));
        stage.feed.build(pieces.into());
        stage.picture([0.0, 1.2, 9.0], [0.0, 0.3, 0.0])
    };
    assert_eq!(changed(&under(&[slab(3.0).1]), &under(&[]), 0), 0);
}
