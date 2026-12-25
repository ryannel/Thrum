//! The picture of a level with what a search found drawn in.

use image::{Rgb, RgbImage};
use thrum_playtest::explore::{Explored, Level};

/// The longest side of a picture, in pixels.
const LONGEST: f32 = 1600.0;
/// The most pixels for a unit of the game.
const LARGEST: f32 = 40.0;
const EDGE: f32 = 24.0;
/// How far beyond a level the picture goes, as a share of its size. Open ground has no end, and a
/// player who goes on across it would leave nothing of the level to see.
const BEYOND: f32 = 0.25;
/// The size of a dot of a letter, in pixels, and the height of a line of the key.
const DOT: f32 = 3.0;
const LINE: f32 = 26.0;

const BEHIND: Rgb<u8> = Rgb([22, 24, 30]);
const SOLID: Rgb<u8> = Rgb([92, 98, 112]);
const NEVER: Rgb<u8> = Rgb([255, 150, 40]);
const WRONG: Rgb<u8> = Rgb([240, 50, 60]);
const WHITE: Rgb<u8> = Rgb([255, 255, 255]);
const LOST: Rgb<u8> = Rgb([235, 90, 235]);
const BACK: Rgb<u8> = Rgb([190, 60, 190]);

/// How a place of the level is a place of the picture.
struct Sheet {
    picture: RgbImage,
    above: bool,
    low: [f32; 2],
    scale: f32,
    height: f32,
}

/// Whether the picture shows a level from above, and a place as that picture has it.
fn flat(level: &Level, at: [f32; 3]) -> [f32; 2] {
    let deep = level.above && level.ground.is_some();
    [at[0], if deep { at[2] } else { at[1] }]
}

/// The corners of what is drawn: the level, and where the player went beside it, up to a point.
fn corners(level: &Level) -> [[f32; 2]; 2] {
    let (low, high) = (flat(level, level.min), flat(level, level.max));
    let mut corners = [low, high];
    for (at, ..) in &level.places {
        let at = flat(level, *at);
        for axis in 0..2 {
            let more = BEYOND * (high[axis] - low[axis]).max(1.0);
            corners[0][axis] = corners[0][axis].min(at[axis].max(low[axis] - more));
            corners[1][axis] = corners[1][axis].max(at[axis].min(high[axis] + more));
        }
    }
    corners
}

/// How many places the player was at lie outside the picture.
pub(super) fn outside(level: &Level) -> usize {
    let [low, high] = corners(level);
    let is_out = |at: [f32; 3]| {
        let at = flat(level, at);
        (0..2).any(|axis| at[axis] < low[axis] || at[axis] > high[axis])
    };
    level.places.iter().filter(|place| is_out(place.0)).count()
}

impl Sheet {
    fn of(level: &Level) -> Self {
        let deep = level.above && level.ground.is_some();
        let [low, high] = corners(level);
        let across = [0, 1].map(|axis| (high[axis] - low[axis]).max(1.0));
        let scale = (LONGEST / across[0].max(across[1])).min(LARGEST);
        let [width, height] = across.map(|side| side.mul_add(scale, 2.0 * EDGE));
        Self {
            picture: RgbImage::from_pixel(pixel(width), pixel(height), BEHIND),
            above: deep,
            low,
            scale,
            height,
        }
    }

    /// The middle of a place in pixels. What is higher in a level seen from the side is higher in
    /// the picture, and what is farther into one seen from above is lower in it.
    fn at(&self, at: [f32; 3]) -> [f32; 2] {
        let deep = if self.above { at[2] } else { at[1] };
        let x = (at[0] - self.low[0]).mul_add(self.scale, EDGE);
        let y = (deep - self.low[1]).mul_add(self.scale, EDGE);
        [x, if self.above { y } else { self.height - y }]
    }

    fn fill(&mut self, [left, top, right, bottom]: [f32; 4], colour: Rgb<u8>) {
        let (width, height) = self.picture.dimensions();
        if right < 0.0 || bottom < 0.0 {
            return;
        }
        for y in pixel(top)..pixel(bottom).max(pixel(top) + 1).min(height) {
            for x in pixel(left)..pixel(right).max(pixel(left) + 1).min(width) {
                if x < width && y < height {
                    self.picture.put_pixel(x, y, colour);
                }
            }
        }
    }

    fn dot(&mut self, at: [f32; 3], radius: f32, colour: Rgb<u8>) {
        let [x, y] = self.at(at);
        self.fill([x - radius, y - radius, x + radius, y + radius], colour);
    }

    /// A mark round a place, with its number beside it.
    fn ring(&mut self, at: [f32; 3], radius: f32, number: Option<usize>, colour: Rgb<u8>) {
        let [x, y] = self.at(at);
        let steps = 120;
        for step in 0..steps {
            #[expect(clippy::cast_precision_loss, reason = "a step round a circle")]
            let turn = step as f32 / steps as f32 * std::f32::consts::TAU;
            let (x, y) = (x + turn.cos() * radius, y + turn.sin() * radius);
            self.fill([x - 1.5, y - 1.5, x + 1.5, y + 1.5], colour);
        }
        if let Some(number) = number {
            self.number(number, [x + radius + 4.0, y - radius - 8.0], colour);
        }
    }

    fn number(&mut self, number: usize, [x, y]: [f32; 2], colour: Rgb<u8>) {
        let digits = number.to_string();
        let wide = width(&digits) + DOT;
        let limit = pixel_of(self.picture.width()) - wide - 2.0;
        let (x, y) = (x.min(limit).max(2.0), y.max(2.0));
        self.fill([x - DOT, y - DOT, x + wide - DOT, y + 6.0 * DOT], BEHIND);
        self.write(&digits, [x, y], colour);
    }

    fn write(&mut self, words: &str, [mut x, y]: [f32; 2], colour: Rgb<u8>) {
        for letter in words.bytes() {
            for (row, bits) in glyph(letter).iter().enumerate() {
                for column in 0..3_u8 {
                    if bits & (4 >> column) != 0 {
                        #[expect(clippy::cast_precision_loss, reason = "one of five rows")]
                        let top = (row as f32).mul_add(DOT, y);
                        let left = f32::from(column).mul_add(DOT, x);
                        self.fill([left, top, left + DOT, top + DOT], colour);
                    }
                }
            }
            x += 4.0 * DOT;
        }
    }

    /// Say under the picture what its colours are, so that it can be read alone.
    fn key(&mut self, drawn: &[(&str, Rgb<u8>)]) {
        let wide = |words: &str| 40.0 + width(words);
        let across = pixel_of(self.picture.width());
        let (mut x, mut line) = (EDGE, 0.0_f32);
        let mut places = Vec::new();
        for (words, colour) in drawn {
            if x > EDGE && x + wide(words) > across {
                (x, line) = (EDGE, line + 1.0);
            }
            places.push((*words, *colour, x, line));
            x += wide(words);
        }
        let top = pixel_of(self.picture.height());
        let below = pixel((line + 1.0).mul_add(LINE, 8.0));
        let mut whole =
            RgbImage::from_pixel(self.picture.width(), self.picture.height() + below, BEHIND);
        image::imageops::replace(&mut whole, &self.picture, 0, 0);
        self.picture = whole;
        for (words, colour, x, line) in places {
            let y = line.mul_add(LINE, top + 4.0);
            self.fill([x, y, x + 15.0, y + 15.0], colour);
            self.write(words, [x + 21.0, y], WHITE);
        }
    }
}

/// How wide words are, in pixels.
fn width(words: &str) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "a few letters")]
    let letters = words.len() as f32;
    letters * 4.0 * DOT
}

/// A digit or a letter, three wide and five high. Only what is written here has one.
const fn glyph(letter: u8) -> [u8; 5] {
    match letter {
        b'0' => [7, 5, 5, 5, 7],
        b'1' => [2, 6, 2, 2, 7],
        b'2' => [7, 1, 7, 4, 7],
        b'3' => [7, 1, 3, 1, 7],
        b'4' => [5, 5, 7, 1, 1],
        b'5' => [7, 4, 7, 1, 7],
        b'6' => [7, 4, 7, 5, 7],
        b'7' => [7, 1, 2, 2, 2],
        b'8' => [7, 5, 7, 5, 7],
        b'9' => [7, 5, 7, 1, 7],
        b'A' => [2, 5, 7, 5, 5],
        b'B' => [6, 5, 6, 5, 6],
        b'C' => [3, 4, 4, 4, 3],
        b'D' => [6, 5, 5, 5, 6],
        b'E' => [7, 4, 6, 4, 7],
        b'F' => [7, 4, 6, 4, 4],
        b'G' => [3, 4, 5, 5, 3],
        b'H' => [5, 5, 7, 5, 5],
        b'I' => [7, 2, 2, 2, 7],
        b'K' => [5, 5, 6, 5, 5],
        b'L' => [4, 4, 4, 4, 7],
        b'N' => [6, 5, 5, 5, 5],
        b'O' => [2, 5, 5, 5, 2],
        b'P' => [6, 5, 6, 4, 4],
        b'R' => [6, 5, 6, 5, 5],
        b'S' => [3, 4, 2, 1, 6],
        b'T' => [7, 2, 2, 2, 2],
        b'U' => [5, 5, 5, 5, 7],
        b'V' => [5, 5, 5, 5, 2],
        _ => [0; 5],
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a place left of or above the picture is at its edge"
)]
const fn pixel(at: f32) -> u32 {
    at as u32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a picture is far below 2^24 across"
)]
const fn pixel_of(at: u32) -> f32 {
    at as f32
}

/// From blue for what is reached at once to yellow for what takes longest.
fn by_time(tick: u64, last: u64) -> Rgb<u8> {
    #[expect(clippy::cast_precision_loss, reason = "a share")]
    let share = (tick as f32 / last.max(1) as f32).clamp(0.0, 1.0);
    let mix = |from: f32, to: f32| pixel(from + (to - from) * share).min(255) as u8;
    Rgb([mix(50.0, 235.0), mix(120.0, 225.0), mix(225.0, 90.0)])
}

/// Draw one level: what is solid, where the player was, where it would stand and never was, and a
/// number at each finding.
pub(super) fn draw(explored: &Explored, index: usize) -> RgbImage {
    let level = &explored.levels[index];
    let mut sheet = Sheet::of(level);
    if let Some((columns, heights)) = &level.ground {
        ground(&mut sheet, level, *columns, heights);
    }
    for [left, low, right, high] in &level.solid {
        let ([x, bottom], [to, top]) =
            (sheet.at([*left, *low, 0.0]), sheet.at([*right, *high, 0.0]));
        sheet.fill([x, top, to, bottom], SOLID);
    }
    let dot = (0.32 * explored.cell * sheet.scale).max(1.0);
    let last = level.places.iter().map(|place| place.1).max().unwrap_or(0);
    for stood in [false, true] {
        for (at, tick, stands) in &level.places {
            if *stands == stood {
                let size = if stood { dot } else { 0.45 * dot };
                sheet.dot(*at, size, by_time(*tick, last));
            }
        }
    }
    for at in &level.unreached {
        sheet.dot(*at, dot, NEVER);
    }
    for thing in level.things.iter().filter(|thing| !thing.reached) {
        sheet.dot(thing.at, (0.5 * dot).max(2.0), WHITE);
    }
    for back in &level.back {
        sheet.ring(back.at, 8.0, None, BACK);
    }
    if let Some(since) = &explored.since {
        for lost in since.lost.iter().filter(|lost| lost.level == level.name) {
            sheet.ring(lost.at, 20.0, None, LOST);
        }
    }
    for (number, finding) in explored.findings.iter().enumerate() {
        if let Some(at) = finding.at.filter(|_| finding.level == level.name) {
            sheet.ring(at, 12.0, Some(number + 1), WRONG);
        }
    }
    let lost = explored.since.iter().flat_map(|since| &since.lost);
    let holds = |words, colour, any: bool| any.then_some((words, colour));
    let key = [
        holds("STOOD AT ONCE", by_time(0, 1), true),
        holds("STOOD LAST", by_time(1, 1), true),
        holds("COULD STAND", NEVER, !level.unreached.is_empty()),
        holds(
            "THING NOT TOUCHED",
            WHITE,
            level.things.iter().any(|thing| !thing.reached),
        ),
        holds("PUT BACK", BACK, !level.back.is_empty()),
        holds(
            "NO LONGER REACHED",
            LOST,
            lost.clone().any(|lost| lost.level == level.name),
        ),
        holds(
            "FINDING",
            WRONG,
            explored
                .findings
                .iter()
                .any(|finding| finding.at.is_some() && finding.level == level.name),
        ),
    ];
    let key: Vec<_> = key.into_iter().flatten().collect();
    sheet.key(&key);
    sheet.picture
}

/// Shade the ground by how high it is, darker where it is low and black where there is none.
fn ground(sheet: &mut Sheet, level: &Level, columns: usize, heights: &[Option<f32>]) {
    let known = heights.iter().flatten().copied();
    let (low, high) = known.fold((f32::MAX, f32::MIN), |(low, high), height| {
        (low.min(height), high.max(height))
    });
    let rows = heights.len() / columns.max(1);
    #[expect(clippy::cast_precision_loss, reason = "a few hundred columns and rows")]
    let step = [
        (level.max[0] - level.min[0]) / columns as f32,
        (level.max[2] - level.min[2]) / rows.max(1) as f32,
    ];
    for (index, height) in heights.iter().enumerate() {
        let Some(height) = height else { continue };
        #[expect(clippy::cast_precision_loss, reason = "a few hundred columns and rows")]
        let place = [(index % columns) as f32, (index / columns) as f32];
        let x = place[0].mul_add(step[0], level.min[0]);
        let z = place[1].mul_add(step[1], level.min[2]);
        let ([left, top], [right, bottom]) = (
            sheet.at([x, 0.0, z]),
            sheet.at([x + step[0], 0.0, z + step[1]]),
        );
        let share = (height - low) / (high - low).max(0.01);
        let grey = pixel(share.mul_add(110.0, 45.0)).min(255) as u8;
        sheet.fill(
            [left, top, right, bottom],
            Rgb([grey, grey, grey.saturating_add(8)]),
        );
    }
}
