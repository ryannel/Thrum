//! Plates and glyphs as the stage draws them, read back texel by texel.

use std::sync::Arc;

use crate::support;

use support::{RECIPES, SDR};
use thrum_render::sprite::{GlyphTile, NamedSheet, SpriteRect};
use thrum_ui::{GlyphSheet, InterfaceConfig, PaintClip, PaintList, Plate, SpriteRow};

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
            ..Plate::default()
        };
        let mut tiles = vec![tile([5, 9], &[255, 0, 255])];
        let paint = |epoch, tiles: &[Arc<GlyphTile>], rows: Vec<SpriteRow>| PaintList {
            extent: EXTENT,
            stamp: None,
            rows: rows.into(),
            clips: Arc::default(),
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

#[test]
fn clips_sweeps_and_kept_edges_are_exact_on_their_pixels() {
    for recipe in RECIPES {
        let Some(gpu) = support::device("interface clips", recipe) else {
            return;
        };
        // A picture of nine texels: a red edge round a blue middle.
        let art: Vec<u8> = (0..9)
            .flat_map(|at| match at {
                4 => [0, 0, 255, 255],
                _ => [255, 0, 0, 255],
            })
            .collect();
        let whole = SpriteRect {
            origin: [0; 2],
            size: [3; 2],
        };
        let sheet = NamedSheet::pixel("frame", support::embedded([3, 3], &art, &[whole]));
        let config = InterfaceConfig {
            sheets: vec![sheet],
            cooked: None,
            row_capacity: 8,
            glyphs: true,
        };
        let (caps, queue) = (&gpu.capabilities, &gpu.queue);
        let mut host = support::host(caps, queue, EXTENT, SDR, Some(config), 0.0)
            .expect("prepare an interface with pictures and a glyph page");
        let view = support::drawable(&gpu.device, EXTENT, SDR);
        let clips = [
            PaintClip {
                low: [10, -4],
                high: [20, 12],
                ..PaintClip::default()
            },
            PaintClip {
                low: [0, 0],
                high: [40, 24],
                radius: 0.0,
                fade: 8.0,
            },
        ];
        let mut shown = |rows: Vec<SpriteRow>| {
            host.source_mut().paint = Some(PaintList {
                extent: EXTENT,
                stamp: None,
                rows: rows.into(),
                clips: clips.into(),
                glyphs: None,
            });
            let image = support::capture(&mut host, &view, EXTENT);
            move |x: u32, y: u32| {
                let at = ((y * EXTENT[0] + x) * 4) as usize;
                [image.rgba[at], image.rgba[at + 1], image.rgba[at + 2]]
            }
        };
        let [red, blue, white, black] = [[255, 0, 0], [0, 0, 255], [255; 3], [0; 3]];
        // The picture fills thirty by eighteen pixels, and its edge stays two pixels wide.
        let mut frame = SpriteRow::new(0, [4.0, 2.0]);
        frame.scale = [10.0, 6.0];
        PaintList::keep_edges(&mut frame, [1.0; 4], 2.0);
        let framed = shown(vec![frame]);
        assert_eq!([3, 4, 5].map(|x| framed(x, 11)), [black, red, red]);
        assert_eq!([7, 18, 30].map(|x| framed(x, 11)), [blue; 3]);
        assert_eq!([32, 33, 34].map(|x| framed(x, 11)), [red, red, black]);
        assert_eq!([2, 3].map(|y| framed(18, y)), [red; 2]);
        // The same one is drawn inside a clip, and a row that names a clip there is not is not drawn.
        frame.layer = 1;
        let cut = shown(vec![frame]);
        assert_eq!(
            [9, 10, 19, 20].map(|x| cut(x, 8)),
            [black, blue, blue, black]
        );
        assert_eq!([11, 12].map(|y| cut(15, y)), [blue, black]);
        frame.layer = 3;
        assert_eq!(shown(vec![frame])(18, 11), black);
        // A clip that fades is clear at its edge and whole inside.
        let plate = Plate {
            fill: [1.0; 4],
            ..Plate::default()
        };
        let mut row = plate.row(1, [0.0; 2], [40.0, 24.0]);
        row.layer = 2;
        let faded = shown(vec![row]);
        let across: Vec<u8> = (0..10).map(|x| faded(x, 12)[0]).collect();
        assert!(
            across.is_sorted() && across[0] < 60 && across[9] == 255,
            "{across:?}"
        );
        // A clock's hand past a quarter takes the first quarter away.
        let swept = Plate {
            swept: 0.25,
            ..plate
        };
        let clock = shown(vec![swept.row(1, [8.0, 0.0], [24.0, 24.0])]);
        assert_eq!(
            [clock(24, 6), clock(24, 18), clock(14, 6)],
            [black, white, white]
        );
        let past = Plate {
            swept: 0.75,
            ..plate
        };
        let clock = shown(vec![past.row(1, [8.0, 0.0], [24.0, 24.0])]);
        assert_eq!([clock(24, 6), clock(24, 18), clock(14, 18)], [black; 3]);
        assert_eq!(clock(14, 6), white);
        // A quarter of a turn stands a wide plate on its end, about the same middle.
        let turned = Plate {
            turned: std::f32::consts::FRAC_PI_2,
            ..plate
        };
        let stood = shown(vec![turned.row(1, [10.0, 8.0], [20.0, 8.0])]);
        assert_eq!(
            [stood(20, 4), stood(20, 20), stood(12, 12)],
            [white, white, black]
        );
    }
}
