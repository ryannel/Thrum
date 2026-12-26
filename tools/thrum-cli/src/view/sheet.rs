//! Puts the pictures of a sheet together, with the words over them.

use std::{path::Path, sync::LazyLock};

use image::{GrayImage, Rgb, RgbImage, imageops};

use super::panels::{DRAWN, GAP, Panel, Sheet, WIDE};

/// Roboto Regular at 20 pixels, a cell of 20 by 26 for each letter from the space to the tilde, with
/// its baseline at 20. It was drawn from `crates/thrum/assets/interface`, whose licence lies there.
static LETTERS: LazyLock<GrayImage> = LazyLock::new(|| {
    let png = include_bytes!("../../support/label-letters.png");
    let read = image::load_from_memory(png).map(|image| image.to_luma8());
    read.expect("the letters are a picture")
});
const CELL: [u32; 2] = [20, 26];
/// How far each letter moves the next one on.
const ADVANCE: [u8; 95] = [
    5, 5, 6, 12, 11, 15, 12, 3, 7, 7, 9, 11, 4, 6, 5, 8, 11, 11, 11, 11, 11, 11, 11, 11, 11, 11, 5,
    4, 10, 11, 10, 9, 18, 13, 12, 13, 13, 11, 11, 14, 14, 5, 11, 13, 11, 17, 14, 14, 13, 14, 12,
    12, 12, 13, 13, 18, 13, 12, 12, 5, 8, 5, 8, 9, 6, 11, 11, 10, 11, 11, 7, 11, 11, 5, 5, 10, 5,
    18, 11, 11, 11, 11, 7, 10, 7, 11, 10, 15, 10, 9, 10, 7, 5, 7, 14,
];

/// How high the words over a sheet are, for the pictures to start under them.
pub(super) const TOP: u32 = 34;
const PAPER: Rgb<u8> = Rgb([24, 26, 29]);
const INK: Rgb<u8> = Rgb([240, 240, 236]);
const RED: Rgb<u8> = Rgb([232, 52, 40]);

/// The sheet of the pictures that `film` holds, one for each panel in order.
pub(super) fn put_together(sheet: &Sheet, title: &str, film: &Path) -> crate::Result<RgbImage> {
    let mut paper = RgbImage::from_pixel(WIDE, sheet.high, PAPER);
    write(&mut paper, title, [6, 4], WIDE, INK);
    for (index, panel) in sheet.panels.iter().enumerate() {
        let file = film.join(format!("{index:04}.png"));
        let drawn = image::open(&file)?.to_rgb8();
        let [left, top, wide, high] = panel.place;
        let [across, upright] = panel.cut;
        let from = [(DRAWN[0] - across) / 2, (DRAWN[1] - upright) / 2];
        let cut = imageops::crop_imm(&drawn, from[0], from[1], across, upright);
        let mut shown = if [across, upright] == [wide, high] {
            cut.to_image()
        } else {
            imageops::resize(&*cut, wide, high, imageops::FilterType::Triangle)
        };
        if index == sheet.marked {
            mark(&mut shown, panel, &sheet.marks);
        }
        if index + 1 == sheet.panels.len() {
            name(&mut shown, panel, &sheet.names);
        }
        label(&mut shown, &panel.title, [0, 0]);
        let mut free = left;
        for (share, words) in &panel.under {
            let middle = left + pixel(share * wide as f32);
            // Where two do not fit side by side, the second goes on after the first.
            let from = middle.saturating_sub(length(words) / 2).max(free);
            write(&mut paper, words, [from, top + high], left + wide, INK);
            free = from + length(words) + 12;
        }
        imageops::replace(&mut paper, &shown, left.into(), top.into());
    }
    Ok(paper)
}

/// The most that an agent sees of a picture without its being made smaller, from the top down.
const SEEN: u32 = 1300;

/// Where a sheet is cut between its rows, for a reader who is shown small pictures: each part's top
/// and height.
pub(super) fn parts(sheet: &Sheet) -> Vec<[u32; 2]> {
    let mut rows: Vec<_> = sheet.panels.iter().map(|panel| panel.place[1]).collect();
    rows.dedup();
    let ends = rows.iter().skip(1).copied().chain([sheet.high]);
    let (mut parts, mut top) = (Vec::new(), 0);
    let mut last = 0;
    for end in ends {
        if end - top > SEEN && last > top {
            parts.push([top, last - top]);
            top = last;
        }
        last = end;
    }
    parts.push([top, sheet.high - top]);
    parts
}

/// Rings with the numbers of what was found, each number where no other one is.
fn mark(shown: &mut RgbImage, panel: &Panel, marks: &[(usize, [f32; 2])]) {
    let [wide, high] = [shown.width(), shown.height()];
    let share = wide as f32 / panel.cut[0] as f32;
    let mut taken = Vec::<[u32; 2]>::new();
    for (number, at) in marks {
        let at = [
            (wide as f32 / 2.0 + at[0] * share).clamp(16.0, wide as f32 - 16.0),
            (high as f32 / 2.0 + at[1] * share).clamp(16.0, high as f32 - 16.0),
        ];
        for y in 0..high {
            for x in 0..wide {
                let off = (x as f32 - at[0]).hypot(y as f32 - at[1]);
                if (off - 13.0).abs() < 1.6 {
                    shown.put_pixel(x, y, RED);
                }
            }
        }
        let words = number.to_string();
        // To the right of its ring and over it, or else further round.
        let places = (0..16).map(|nth: u32| {
            let down = pixel(at[1]).saturating_sub(24) + nth / 2 * 22;
            let left = pixel(at[0]).saturating_sub(14 + length(&words));
            [
                if nth.is_multiple_of(2) {
                    pixel(at[0]) + 14
                } else {
                    left
                },
                down,
            ]
        });
        let free = |corner: &[u32; 2]| {
            let over = |other: &[u32; 2]| {
                corner[0].abs_diff(other[0]) < 24 && corner[1].abs_diff(other[1]) < 20
            };
            corner[1] + CELL[1] <= high && !taken.iter().any(over)
        };
        let mut places = places.peekable();
        let first = places.peek().copied().unwrap_or_default();
        let corner = places.find(free).unwrap_or(first);
        taken.push(corner);
        for [x, y] in [[0, 1], [2, 1], [1, 0], [1, 2]] {
            write(
                shown,
                &words,
                [corner[0] + x - 1, corner[1] + y],
                wide,
                PAPER,
            );
        }
        write(shown, &words, [corner[0], corner[1] + 1], wide, RED);
    }
}

/// What things are called, each above and to the right of where it stands, on a line of its own.
fn name(shown: &mut RgbImage, panel: &Panel, names: &[(String, [f32; 2])]) {
    let [wide, high] = [shown.width(), shown.height()];
    let share = wide as f32 / panel.cut[0] as f32;
    let mut taken = Vec::<[u32; 3]>::new();
    for (words, at) in names {
        let at = [
            wide as f32 / 2.0 + at[0] * share,
            high as f32 / 2.0 + at[1] * share,
        ];
        let inside = at[0] >= 0.0 && at[1] >= 0.0 && at[0] < wide as f32 && at[1] < high as f32;
        if !inside {
            continue;
        }
        let [x, y] = at.map(pixel);
        let left = (x + 8).min(wide.saturating_sub(length(words) + 8));
        let free = |top: &u32| {
            let over = |[from, to, other]: &[u32; 3]| {
                left < *to && left + length(words) + 8 > *from && top.abs_diff(*other) < CELL[1]
            };
            !taken.iter().any(over)
        };
        // As high over it as is free, and a crowd of one sort of thing is named as far as it can be.
        let mut tops = (0..8).filter_map(|nth| y.checked_sub(34 + nth * CELL[1]));
        let Some(top) = tops.find(free) else {
            continue;
        };
        for down in top..y.min(high) {
            shown.put_pixel(x.min(wide - 1), down, INK);
        }
        taken.push([left, left + length(words) + 8, top]);
        label(shown, words, [left, top]);
    }
}

/// Words on a dark strip, so that they read over any picture.
fn label(shown: &mut RgbImage, words: &str, [left, top]: [u32; 2]) {
    let right = (left + length(words) + 8).min(shown.width());
    for y in top..(top + CELL[1]).min(shown.height()) {
        for x in left..right {
            let pixel = shown.get_pixel_mut(x, y);
            pixel.0 = pixel.0.map(|channel| channel / 3);
        }
    }
    let most = shown.width();
    write(shown, words, [left + 4, top], most, INK);
}

/// Which pixel a place on a picture is in.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a float that is out of range ends at the nearest pixel there is"
)]
fn pixel(at: f32) -> u32 {
    at as u32
}

fn letter(letter: char) -> usize {
    // What the letters do not have is a question mark.
    let place = u32::from(letter).wrapping_sub(u32::from(' '));
    usize::try_from(place)
        .ok()
        .filter(|place| *place < ADVANCE.len())
        .unwrap_or(31)
}

pub(crate) fn length(words: &str) -> u32 {
    words
        .chars()
        .map(|own| u32::from(ADVANCE[letter(own)]))
        .sum()
}

/// Write on one line from `left` and `top`, as far as `most`.
pub(crate) fn write(
    on: &mut RgbImage,
    words: &str,
    [left, top]: [u32; 2],
    most: u32,
    ink: Rgb<u8>,
) {
    let mut pen = left;
    for own in words.chars() {
        let place = letter(own);
        let cell = u32::try_from(place).unwrap_or(0) * CELL[0];
        for y in 0..CELL[1] {
            for x in 0..CELL[0] {
                let share = u32::from(LETTERS.get_pixel(cell + x, y).0[0]);
                // A letter's cell starts a pixel before it.
                let (x, y) = ((pen + x).saturating_sub(1), top + y);
                if share == 0 || x >= most.min(on.width()) || y >= on.height() {
                    continue;
                }
                let pixel = on.get_pixel_mut(x, y);
                for (own, ink) in pixel.0.iter_mut().zip(ink.0) {
                    let mixed = u32::from(*own) * (255 - share) + u32::from(ink) * share;
                    *own = u8::try_from(mixed / 255).unwrap_or(255);
                }
            }
        }
        pen += u32::from(ADVANCE[place]);
        if pen + GAP > most {
            break;
        }
    }
}
