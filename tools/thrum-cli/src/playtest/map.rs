//! The picture of a level with what a search found drawn in.

use image::{Rgb, RgbImage};
use thrum_playtest::explore::{Explored, Level};

/// The longest side of a picture, in pixels.
const LONGEST: f32 = 1600.0;
/// The most pixels for a unit of the game.
const LARGEST: f32 = 40.0;
const EDGE: f32 = 24.0;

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

impl Sheet {
    fn of(level: &Level) -> Self {
        let deep = level.above && level.ground.is_some();
        let flat = |at: [f32; 3]| [at[0], if deep { at[2] } else { at[1] }];
        let (low, high) = (flat(level.min), flat(level.max));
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

    fn number(&mut self, number: usize, [mut x, y]: [f32; 2], colour: Rgb<u8>) {
        let size = 3.0;
        let digits = number.to_string();
        #[expect(clippy::cast_precision_loss, reason = "a few digits")]
        let wide = digits.len() as f32 * 4.0 * size + size;
        let limit = pixel_of(self.picture.width()) - wide - 2.0;
        x = x.min(limit).max(2.0);
        let y = y.max(2.0);
        self.fill(
            [x - size, y - size, x + wide - size, y + 6.0 * size],
            BEHIND,
        );
        for digit in digits.bytes() {
            for (row, bits) in DIGITS[usize::from(digit - b'0')].iter().enumerate() {
                for column in 0..3_u8 {
                    if bits & (4 >> column) != 0 {
                        #[expect(clippy::cast_precision_loss, reason = "one of five rows")]
                        let top = (row as f32).mul_add(size, y);
                        let left = f32::from(column).mul_add(size, x);
                        self.fill([left, top, left + size, top + size], colour);
                    }
                }
            }
            x += 4.0 * size;
        }
    }
}

/// The ten digits, three wide and five high.
const DIGITS: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 3, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 2, 2, 2],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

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
