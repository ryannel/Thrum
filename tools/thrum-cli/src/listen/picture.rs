//! What was heard on one page: how loud it was, what was in it at each pitch, and a line for each
//! sound that says when it came through and when it was hidden.

use image::{Rgb, RgbImage};
use thrum_hearing::{Report, Sound, columns};

use crate::view::sheet::{length, write};

const WIDE: u32 = 1240;
/// Where the plots begin and how wide they are. The names stand left of them.
const LEFT: u32 = 260;
const PLOT: u32 = WIDE - LEFT - 20;
const LOUD: [u32; 2] = [36, 84];
const PITCH: [u32; 2] = [130, 300];
const ROW: u32 = 26;
/// The most sounds that have a line.
const MOST: usize = 16;
/// The pitches at the foot and the head of the spectrogram, in Hz.
const PITCHES: [f64; 2] = [60.0, 16_000.0];

const PAPER: Rgb<u8> = Rgb([24, 26, 29]);
const FIELD: Rgb<u8> = Rgb([12, 13, 16]);
const LINE: Rgb<u8> = Rgb([58, 62, 68]);
const INK: Rgb<u8> = Rgb([240, 240, 236]);
const FAINT: Rgb<u8> = Rgb([150, 154, 160]);
const RED: Rgb<u8> = Rgb([235, 64, 48]);
const CURVE: Rgb<u8> = Rgb([96, 178, 232]);
/// A sound that comes through, and one that is hidden.
const CLEAR: [f32; 3] = [92.0, 206.0, 122.0];
const HIDDEN: [f32; 3] = [196.0, 74.0, 52.0];
/// The colours of the spectrogram, from quiet to loud.
const HEAT: [[f32; 3]; 5] = [
    [12.0, 13.0, 16.0],
    [58.0, 24.0, 92.0],
    [168.0, 46.0, 98.0],
    [242.0, 124.0, 52.0],
    [252.0, 240.0, 176.0],
];

struct Page {
    paper: RgbImage,
    /// The run's second that the page begins at, and how many it shows.
    from: f32,
    seconds: f32,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a place on the page"
)]
fn whole(at: f32) -> u32 {
    at.max(0.0).round() as u32
}

impl Page {
    fn across(&self, second: f32) -> u32 {
        LEFT + whole((second - self.from) / self.seconds.max(0.001) * PLOT as f32).min(PLOT)
    }

    fn fill(&mut self, [left, top]: [u32; 2], [right, foot]: [u32; 2], ink: Rgb<u8>) {
        for y in top..foot.min(self.paper.height()) {
            for x in left..right.min(WIDE) {
                self.paper.put_pixel(x, y, ink);
            }
        }
    }

    fn words(&mut self, words: &str, at: [u32; 2], ink: Rgb<u8>) {
        write(&mut self.paper, words, at, WIDE, ink);
    }

    /// Words that end left of the plots.
    fn beside(&mut self, words: &str, top: u32, ink: Rgb<u8>) {
        let left = (LEFT - 8).saturating_sub(length(words));
        self.words(words, [left, top], ink);
    }

    fn loudness(&mut self, report: &Report) {
        let [top, high] = LOUD;
        self.fill([LEFT, top], [LEFT + PLOT, top + high], FIELD);
        let at = |level: f32| top + whole(((-level) / 60.0).clamp(0.0, 1.0) * high as f32);
        for level in [-20.0, -40.0] {
            self.fill([LEFT, at(level)], [LEFT + PLOT, at(level) + 1], LINE);
            self.beside(&format!("{level:.0}"), at(level) - 14, FAINT);
        }
        self.words("LUFS", [8, top + 28], FAINT);
        for x in 0..PLOT {
            let second = x as f32 / PLOT as f32 * self.seconds;
            // A reading is of the 400 ms before it, and is shown in the middle of them.
            let step = (whole(second * 10.0) as usize + 1).min(report.momentary.len());
            let Some(level) = step
                .checked_sub(1)
                .and_then(|step| report.momentary.get(step))
            else {
                continue;
            };
            self.fill([LEFT + x, at(*level)], [LEFT + x + 1, top + high], CURVE);
        }
        for span in report.limited.iter().flat_map(|own| &own.spans) {
            let from = self.across(span.from);
            let to = self.across(span.to).max(from + 2);
            self.fill([from, top], [to, top + 10], RED);
        }
    }

    fn pitches(&mut self, frames: &[[f32; 2]]) {
        let [top, high] = PITCH;
        let shown = columns(frames, PLOT as usize, high as usize, PITCHES);
        let highest = shown
            .levels
            .iter()
            .flatten()
            .fold(-120.0_f32, |a, b| a.max(*b));
        for (x, levels) in (LEFT..).zip(&shown.levels) {
            for (y, level) in (0..high).rev().zip(levels) {
                // Seventy decibels from the darkest to the brightest.
                let share = ((level - highest) / 70.0 + 1.0).clamp(0.0, 1.0) * 4.0;
                let from = (whole(share.floor()) as usize).min(3);
                let part = share - from as f32;
                let ink = std::array::from_fn(|own| {
                    let [a, b] = [HEAT[from][own], HEAT[from + 1][own]];
                    u8::try_from(whole(a + (b - a) * part)).unwrap_or(255)
                });
                self.paper.put_pixel(x, top + y, Rgb(ink));
            }
        }
        for (hz, words) in [(100.0, "100 Hz"), (1000.0, "1 kHz"), (10_000.0, "10 kHz")] {
            #[expect(clippy::cast_possible_truncation, reason = "a share of the page")]
            let up = ((hz / PITCHES[0]).ln() / (PITCHES[1] / PITCHES[0]).ln()) as f32;
            let y = top + high - whole(up * high as f32);
            self.fill([LEFT - 5, y], [LEFT, y + 1], FAINT);
            self.beside(words, y - 14, FAINT);
        }
    }

    /// The names of the sounds over the spectrogram, each where it is first heard.
    fn names(&mut self, sounds: &[&Sound]) {
        let [top, high] = PITCH;
        let mut taken: Vec<[u32; 3]> = Vec::new();
        for (number, sound) in (1..).zip(sounds) {
            let Some(first) = sound.plays.first() else {
                continue;
            };
            let words = shortened(format!("{number} {}", short(&sound.name)));
            let wide = length(&words) + 8;
            let at = self.across(first.from.max(0.0));
            let left = at.min(LEFT + PLOT - wide);
            let free = |row: &u32| {
                taken
                    .iter()
                    .all(|[from, to, own]| own != row || left + wide + 6 < *from || left > *to + 6)
            };
            let row = (0..high / ROW).find(free).unwrap_or(0);
            taken.push([left, left + wide, row]);
            let y = top + row * ROW;
            self.fill([at, y], [at + 1, top + high], FAINT);
            self.fill([left, y], [left + wide, y + ROW - 2], PAPER);
            self.words(&words, [left + 4, y - 1], INK);
        }
    }

    fn lines(&mut self, sounds: &[&Sound], top: u32) {
        for (number, sound) in (1..).zip(sounds) {
            let y = top + (number - 1) * ROW;
            let name = shortened(format!("{number} {}", short(&sound.name)));
            self.words(&name, [8, y - 2], INK);
            self.fill([LEFT, y], [LEFT + PLOT, y + ROW - 4], FIELD);
            for span in &sound.when {
                let share = span.through.unwrap_or(1.0);
                let ink = std::array::from_fn(|own| {
                    let ink = HIDDEN[own] + (CLEAR[own] - HIDDEN[own]) * share;
                    u8::try_from(whole(ink)).unwrap_or(255)
                });
                let from = self.across(span.from);
                let to = self.across(span.to).max(from + 2);
                self.fill([from, y + 3], [to, y + ROW - 7], Rgb(ink));
            }
        }
    }

    fn times(&mut self, top: u32) {
        let steps = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 60.0, 120.0, 300.0];
        let step = steps.into_iter().find(|step| self.seconds / step <= 14.0);
        let step = step.unwrap_or(900.0);
        let first = whole((self.from / step).ceil());
        for nth in first..=first + whole(self.seconds / step) {
            let second = nth as f32 * step;
            if second > self.from + self.seconds {
                break;
            }
            let x = self.across(second);
            let words = if step < 1.0 {
                format!("{second:.1}")
            } else {
                format!("{second:.0}")
            };
            self.fill([x, top], [x + 1, top + 5], FAINT);
            let left = x - (length(&words) / 2).min(x);
            self.words(&words, [left.min(WIDE - 30), top + 3], FAINT);
        }
        self.words("seconds", [8, top + 3], FAINT);
    }
}

/// A sound's name without the folder that most of them share.
fn short(name: &str) -> &str {
    name.strip_prefix("sounds/").unwrap_or(name)
}

/// A sound's number and name, as much of it as has room beside the plots.
fn shortened(mut name: String) -> String {
    while length(&name) > LEFT - 16 {
        name.pop();
    }
    name
}

/// Draw a sound with what is known of it.
pub(super) fn draw(name: &str, frames: &[[f32; 2]], report: &Report) -> RgbImage {
    let sounds: Vec<&Sound> = report.sounds.iter().take(MOST).collect();
    let rows = u32::try_from(sounds.len()).unwrap_or(0) * ROW;
    let lines = PITCH[0] + PITCH[1] + 10;
    let mut page = Page {
        paper: RgbImage::from_pixel(WIDE, lines + rows + 58, PAPER),
        from: report.from,
        seconds: super::seconds(frames),
    };
    let clips = report.limited.as_ref().filter(|own| own.over > 0.0);
    let clips = clips.map_or_else(String::new, |own| {
        format!("   clips by {:.1} dB, marked red", own.over)
    });
    let long = if report.from > 0.0 {
        format!(
            "{:.1} to {:.1} s",
            report.from,
            report.from + report.seconds
        )
    } else {
        format!("{:.1} s", report.seconds)
    };
    let title = format!(
        "{name}   {long}   {:.1} LUFS   true peak {:.1} dBTP{clips}",
        report.loudness, report.peak
    );
    page.words(&title, [8, 5], INK);
    page.loudness(report);
    page.pitches(frames);
    page.names(&sounds);
    page.lines(&sounds, lines);
    page.times(lines + rows + 2);
    if !sounds.is_empty() {
        let left = LEFT + PLOT - 330;
        page.fill(
            [left, lines + rows + 36],
            [left + 14, lines + rows + 48],
            ink(CLEAR),
        );
        page.words("comes through", [left + 20, lines + rows + 29], FAINT);
        let left = left + 170;
        page.fill(
            [left, lines + rows + 36],
            [left + 14, lines + rows + 48],
            ink(HIDDEN),
        );
        page.words("hidden", [left + 20, lines + rows + 29], FAINT);
    }
    page.paper
}

fn ink(colour: [f32; 3]) -> Rgb<u8> {
    Rgb(colour.map(|own| u8::try_from(whole(own)).unwrap_or(255)))
}
