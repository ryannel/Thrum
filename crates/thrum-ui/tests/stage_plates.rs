//! Plates and glyphs as the stage draws them, read back texel by texel.

use std::sync::Arc;

use crate::support;

use support::{RECIPES, SDR};
use thrum_render::sprite::GlyphTile;
use thrum_ui::{GlyphSheet, InterfaceConfig, PaintList, Plate, SpriteRow};

const EXTENT: [u32; 2] = [40, 24];

fn tile(origin: [u32; 2], coverage: &[u8]) -> Arc<GlyphTile> {
    Arc::new(GlyphTile {
        origin,
        size: [u32::try_from(coverage.len()).expect("a short row"), 1],
        coverage: coverage.into(),
    })
}

fn glyph(frame: u32, position: [f64; 2]) -> SpriteRow {
    let mut row = SpriteRow::new(frame, position);
    row.tint = [1.0; 4];
    row
}

#[test]
fn a_plate_and_its_letters_are_exact_on_their_pixels() {
    for recipe in RECIPES {
        let Some(gpu) = support::device("interface plates", recipe) else {
            return;
        };
        let config = InterfaceConfig {
            sheets: Vec::new(),
            cooked: None,
            row_capacity: 8,
            glyphs: true,
        };
        let mut host = support::host(
            &gpu.capabilities,
            &gpu.queue,
            EXTENT,
            SDR,
            Some(config),
            0.0,
        )
        .expect("prepare an interface with a glyph page");
        let view = support::drawable(&gpu.device, EXTENT, SDR);
        let plate = Plate {
            radius: 6.0,
            fill: [0.0, 0.0, 1.0, 1.0],
            border: 2.0,
            edge: [1.0, 0.0, 0.0, 1.0],
            blur: 0.0,
        };
        let mut tiles = vec![tile([5, 9], &[255, 0, 255])];
        let paint = |epoch, tiles: &[Arc<GlyphTile>], rows: Vec<SpriteRow>| PaintList {
            extent: EXTENT,
            stamp: None,
            rows: rows.into(),
            glyphs: Some(Arc::new(GlyphSheet {
                epoch,
                tiles: tiles.to_vec(),
            })),
        };
        let mut shown = |list: PaintList| {
            host.source_mut().paint = Some(list);
            let image = support::capture(&mut host, &view, EXTENT);
            move |x: u32, y: u32| {
                let at = ((y * EXTENT[0] + x) * 4) as usize;
                // The drawable stores blue first.
                [image.rgba[at], image.rgba[at + 1], image.rgba[at + 2]]
            }
        };
        let [red, blue, white, black] = [[255, 0, 0], [0, 0, 255], [255; 3], [0; 3]];
        let base = plate.row(0, [4.0, 2.0], [30.0, 20.0]);
        let first = shown(paint(1, &tiles, vec![base, glyph(1, [10.0, 8.0])]));
        // The corner is round, the edge is the border's and the middle is the fill's.
        assert_eq!(first(4, 2), black);
        assert_eq!(first(20, 2), red);
        assert_eq!(first(20, 3), red);
        assert_eq!(first(20, 4), blue);
        assert_eq!(first(33, 12), red);
        assert_eq!(first(34, 12), black);
        assert_eq!(
            [10, 11, 12, 13].map(|x| first(x, 8)),
            [white, blue, white, blue]
        );
        // A letter added to the same page joins the ones there.
        tiles.push(tile([200, 700], &[0, 255]));
        let more = vec![base, glyph(1, [10.0, 8.0]), glyph(2, [10.0, 10.0])];
        let second = shown(paint(1, &tiles, more));
        assert_eq!([10, 11, 12].map(|x| second(x, 8)), [white, blue, white]);
        assert_eq!([10, 11, 12].map(|x| second(x, 10)), [blue, white, blue]);
        // A new page forgets both.
        let fresh = [tile([5, 9], &[255])];
        let third = shown(paint(
            2,
            &fresh,
            vec![base, glyph(1, [10.0, 8.0]), glyph(2, [10.0, 10.0])],
        ));
        assert_eq!([10, 11, 12].map(|x| third(x, 8)), [white, blue, blue]);
        assert_eq!(third(11, 10), blue);
        // A blurred plate fades from inside its box to outside it, with no edge.
        let soft = Plate {
            fill: [1.0, 1.0, 1.0, 1.0],
            blur: 4.0,
            ..Plate::default()
        };
        let row = soft.row(0, [10.0, 6.0], [20.0, 12.0]);
        let fade = shown(paint(2, &fresh, vec![row]));
        let across: Vec<u8> = (5..16).map(|x| fade(x, 12)[0]).collect();
        assert_eq!((across[0], across[10]), (0, 255), "{across:?}");
        assert!(
            across.is_sorted() && across[4] > 40 && across[4] < 220,
            "{across:?}"
        );
    }
}
