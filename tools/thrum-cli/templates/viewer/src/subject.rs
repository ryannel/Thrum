//! What `thrum view` says of the model: lines of words, which it writes and this reads.

use crate::rules::{Row, Sheet, What};
use thrum::{List, prelude::*};

/// The model, and what is told of it in the window.
pub struct Subject {
    pub sheet: Sheet,
    pub low: [f32; 3],
    pub high: [f32; 3],
    /// Degrees that turn its front to -z.
    pub turn: f32,
    /// Where its origin goes, for its middle to be over the world's and its feet on the ground.
    pub at: [f32; 3],
    pub clips: Vec<(&'static str, ModelClip)>,
    pub pages: Vec<Page>,
    pub notes: Vec<String>,
}

/// How one picture of a sheet is taken.
pub struct Page {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub fov: f32,
    /// How high the Sun stands and where, in degrees.
    pub sun: [f32; 2],
    /// How much of the Moon shines.
    pub moon: f32,
    /// Whether the model is plain clay.
    pub clay: bool,
}

/// The words after the first of a line, one number after the other.
struct Numbers<'t>(std::str::SplitWhitespace<'t>);

impl Numbers<'_> {
    fn next(&mut self) -> f32 {
        self.0
            .next()
            .and_then(|word| word.parse().ok())
            .unwrap_or(0.0)
    }

    fn ends(&mut self) -> [f32; 3] {
        [self.next(), self.next(), self.next()]
    }

    fn place(&mut self) -> Vec3 {
        let [x, y, z] = self.ends();
        vec3(x, y, z)
    }

    fn num(&mut self) -> Num {
        num(self.next())
    }
}

/// The name of a clip, whose line ends are written as `\n` and `\r` to keep it on one line.
fn named(written: &str) -> String {
    let mut letters = written.chars();
    let mut name = String::new();
    while let Some(letter) = letters.next() {
        name.push(match letter {
            '\\' => match letters.next() {
                Some('n') => '\n',
                Some('r') => '\r',
                other => other.unwrap_or(letter),
            },
            letter => letter,
        });
    }
    name
}

impl Subject {
    pub fn read(text: &str) -> Self {
        let (mut name, mut clips) = ("", Vec::new());
        let (mut low, mut high, mut turn, mut at) = ([0.0; 3], [0.0; 3], 0.0, [0.0; 3]);
        let mut pages = Vec::<Page>::new();
        let mut rows = List::new();
        let (mut notes, mut ticks) = (Vec::new(), 1);
        for line in text.lines() {
            let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
            let mut read = Numbers(rest.split_whitespace());
            match word {
                // A name lives as long as the program, which shows one model.
                "model" => name = rest.to_owned().leak(),
                "note" => notes.push(rest.to_owned()),
                "ticks" => ticks = read.next() as u32,
                "box" => (low, high) = (read.ends(), read.ends()),
                "stand" => (turn, at) = (read.next(), read.ends()),
                "clip" => {
                    let (seconds, clip) = rest.split_once(' ').unwrap_or_default();
                    let clip = &*named(clip).leak();
                    let seconds = seconds.parse().unwrap_or(0.0);
                    clips.push((clip, ModelClip::new(name, clip, seconds)));
                }
                "panel" => pages.push(Page {
                    eye: read.ends(),
                    target: read.ends(),
                    fov: read.next(),
                    sun: [read.next(), read.next()],
                    moon: read.next(),
                    clay: read.next() > 0.0,
                }),
                _ => {
                    let at = read.place();
                    let what = match word {
                        "copy" => {
                            let turn = read.num();
                            let clip = Some(read.next()).filter(|clip| *clip >= 0.0);
                            let clip = clip.and_then(|clip| clips.get(clip as usize));
                            let moment = read.next();
                            What::Model {
                                turn,
                                pose: clip.map(|(_, clip)| (*clip, seconds(f64::from(moment)))),
                            }
                        }
                        "solid" => What::Solid {
                            turn: read.num(),
                            moves: read.next() > 0.0,
                        },
                        "person" => What::Person,
                        "rule" => What::Measure {
                            stripe: read.num(),
                            stripes: read.next() as u32,
                        },
                        "lamp" => What::Lamp {
                            reach: read.num(),
                            lumens: read.num(),
                        },
                        _ => continue,
                    };
                    let page = (pages.len() as u32).saturating_sub(1);
                    let _fits = rows.push(Row { page, at, what });
                }
            }
        }
        Self {
            sheet: Sheet {
                model: ModelAsset::new(name, low, high),
                stands: ModelAsset::new("thrum-stands", low, high),
                moves: ModelAsset::new("thrum-moves", low, high),
                pages: pages.len() as u32,
                ticks,
                rows,
            },
            low,
            high,
            turn,
            at,
            clips,
            pages,
            notes,
        }
    }
}
