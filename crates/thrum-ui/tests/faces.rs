//! An outline face set and drawn at whole pixel sizes, on the CPU.

use std::{path::Path, sync::LazyLock};

use thrum_ui::{Alignment, Atlas, Face, FaceText, TextRun};

static ROBOTO: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let fonts = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/game-ui/font-source/type/Roboto-Regular.ttf");
    std::fs::read(fonts).expect("the font fixture")
});

fn face() -> Face {
    Face::new(ROBOTO.clone()).expect("Roboto")
}

fn text(pixels: u32, width: u32) -> FaceText {
    FaceText {
        pixels,
        width,
        alignment: Alignment::Left,
        tabular_digits: false,
        leading: 0.0,
        tracking: 0.0,
    }
}

fn size(face: &Face, value: &str, set: FaceText) -> [u32; 2] {
    TextRun::of_face(face, value, set).size()
}

#[test]
fn a_line_too_long_wraps_and_keeps_every_letter() {
    let face = face();
    let value = "Push the incomprehensibilities onto the plate";
    let whole = TextRun::of_face(&face, value, text(20, 4000));
    let letters = value.chars().filter(|ch| *ch != ' ').count();
    let one = size(&face, "A", text(20, 4000))[1];
    assert_eq!(whole.size()[1], one);
    for width in [400, 200, 90, 40, 12, 1] {
        let run = TextRun::of_face(&face, value, text(20, width));
        // Spaces at a break may go; a letter never does.
        let drawn = value
            .chars()
            .map(|ch| TextRun::of_face(&face, &ch.to_string(), text(20, 99)));
        let blank = drawn.filter(|run| run.glyphs().is_empty()).count();
        assert!(run.glyphs().len() + blank >= letters, "{width}");
        assert!(run.size()[1] > one, "{width}");
        assert!(!run.elided(), "{width}");
        if width >= 40 {
            assert!(run.size()[0] <= width + 1, "{width}: {:?}", run.size());
        }
    }
}

#[test]
fn pairs_are_kerned_and_an_accent_typed_apart_is_one_letter() {
    let face = face();
    let wide = |value: &str| size(&face, value, text(200, 9000))[0];
    assert!(wide("AV") < wide("A") + wide("V"), "the font's own pairs");
    assert_eq!(wide("e\u{301}"), wide("é"));
    let run = TextRun::of_face(&face, "Ma\u{308}rz", text(20, 900));
    assert_eq!(run.glyphs().len(), 4);
}

#[test]
fn a_heavier_face_has_more_ink_and_nearly_the_same_width() {
    let [plain, heavy] = [face(), face().heavier(0.02)];
    let [a, b] = [&plain, &heavy].map(|face| f64::from(size(face, "Beacon", text(100, 9000))[0]));
    assert!(b > a && b < 1.08 * a, "{a} {b}");
    let ink = |face: Face| {
        let run = TextRun::of_face(&face, "Beacon", text(100, 9000));
        let mut atlas = Atlas::new(vec![face]);
        atlas.marks(0, 100, &run, false);
        let coverage = |byte: &u8| u64::from(*byte);
        let sheet = atlas.sheet();
        let tiles = sheet.tiles.iter();
        tiles
            .flat_map(|tile| tile.coverage.iter().map(coverage))
            .sum::<u64>()
    };
    assert!(ink(heavy) > ink(plain) * 6 / 5);
}

#[test]
fn arrows_are_drawn_and_an_unknown_letter_is_an_empty_box() {
    let face = face();
    for arrow in ['←', '↑', '→', '↓'] {
        assert!(face.has(arrow), "{arrow}");
    }
    assert!(!face.has('漢'));
    let run = TextRun::of_face(&face, "←漢", text(30, 900));
    let mut atlas = Atlas::new(vec![face]);
    assert_eq!(atlas.marks(0, 30, &run, false).len(), 2);
}

#[test]
fn a_letter_is_drawn_once_and_a_full_page_starts_again() {
    let mut atlas = Atlas::new(vec![face()]);
    let set = |atlas: &mut Atlas, value: &str, pixels| {
        let run = TextRun::of_face(atlas.face(0), value, text(pixels, 1 << 20));
        atlas.marks(0, pixels, &run, false);
        atlas.sheet().tiles.len()
    };
    assert_eq!(set(&mut atlas, "banana", 20), 3);
    assert_eq!(set(&mut atlas, "a nab", 20), 3);
    assert_eq!(set(&mut atlas, "ban", 21), 6);
    let letters: String = ('a'..='z').chain('A'..='Z').collect();
    let mut pixels = 60;
    while !atlas.full() {
        set(&mut atlas, &letters, pixels);
        pixels += 1;
    }
    // Tiles never share a texel.
    let sheet = atlas.sheet();
    let boxes: Vec<_> = sheet
        .tiles
        .iter()
        .map(|tile| (tile.origin, tile.size))
        .collect();
    for (index, (origin, size)) in boxes.iter().enumerate() {
        assert!((0..2).all(|axis| origin[axis] + size[axis] <= thrum_ui::GlyphSheet::PAGE));
        for (other, extent) in &boxes[index + 1..] {
            let apart = (0..2).any(|axis| {
                origin[axis] + size[axis] <= other[axis]
                    || other[axis] + extent[axis] <= origin[axis]
            });
            assert!(apart);
        }
    }
    let epoch = sheet.epoch;
    atlas.restart();
    assert!(!atlas.full() && atlas.sheet().epoch == epoch + 1);
    assert_eq!(set(&mut atlas, "ban", 21), 3);
}

#[test]
fn bytes_that_are_not_a_font_are_refused() {
    assert!(Face::new(&b"OTTO, but not really"[..]).is_err());
    assert!(Face::new(ROBOTO[..2000].to_vec()).is_err());
}
