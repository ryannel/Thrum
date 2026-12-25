//! Where everything in the interface stands, in whole output pixels.
//!
//! A frame function says what is on the screen and in which of nine places. This decides the rest:
//! how large a point is on this picture, how wide a column has to be, where a line breaks, what
//! stands on a panel and what on the scene, and what moves aside when two places meet. A line takes
//! the width it needs up to [`MEASURE`], and nothing is ever shortened: a column that is too tall
//! is set a little smaller and then scrolls, and what still stands under another is named in
//! [`Placed::cut`].

use std::{collections::HashMap, sync::Arc};

use thrum_ui::{Alignment, Atlas, Face, FaceError, FaceText, Marks, Plate, Shadow, TextRun};

use crate::{
    Size, Theme,
    frame::{
        touch::TouchOverlay,
        ui::{Align, Control, Element, Glyph, Group, Look, Place, Prompt, Works, linear},
    },
};

use super::Identity;

mod lanes;
mod scroll;
mod values;

pub(super) use scroll::{Band, BandKey};
pub(super) use values::{Grip, Part};

/// The longest line of text, about sixty letters.
const MEASURE: f64 = 480.0;
/// Space between the edge of the picture's safe area and the interface.
const EDGE: f64 = 18.0;
/// Space between two groups that stand together.
const BETWEEN: f64 = 8.0;
/// A bar's length, unless its column is wider.
const BAR: f64 = 168.0;
/// Width of the buttons on a page.
const PAGE_BUTTON: f64 = 280.0;
/// How wide the rows and how tall the whole of a menu with pages is, where there is room.
const FRAME: [f64; 2] = [480.0, 560.0];
/// How far a column too tall for the picture may be reduced, step by step.
const REDUCED: [f64; 7] = [1.0, 0.92, 0.84, 0.76, 0.68, 0.6, 0.52];
/// How many of them a menu may take before it scrolls: it is there to be read and pressed.
const MENU_REDUCED: usize = 3;

const BODY: usize = 0;
const HEADING: usize = 1;
const OWN_BODY: usize = 2;
const OWN_HEADING: usize = 3;

/// The picture and what of it the interface may use, in output pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Canvas {
    pub(super) extent: [f64; 2],
    /// Left, top, right and bottom insets.
    pub(super) insets: [f64; 4],
    /// Output pixels to a point.
    pub(super) unit: f64,
    /// Output pixels to a point of the touch controls, which keep a thumb's size.
    pub(super) touch: f64,
}

impl Canvas {
    pub(super) fn new(extent: [u32; 2], insets: [f64; 4], density: f64, scale: f32) -> Self {
        let extent = extent.map(f64::from);
        let [width, height] = extent;
        // Text keeps its share of the picture: 16 points of the 720 a wide one has from top to
        // bottom, or of the 420 a tall one has across.
        let share = if width >= height {
            (width / 1280.0).min(height / 720.0)
        } else {
            (width / 420.0).min(height / 720.0)
        };
        // It is never smaller than that many points of the display itself, which is what an eye
        // at that display's distance reads. A small window gives up a quarter of it.
        let room = (width.min(height) / (420.0 * density)).clamp(0.75, 1.0);
        let unit = share.max(density * room) * f64::from(scale);
        Self {
            extent,
            insets,
            // Ordinary text is a whole number of pixels, and everything else follows it.
            unit: (16.0 * unit).round().max(9.0) / 16.0,
            touch: density,
        }
    }

    /// Left, top, right and bottom of what may hold the interface.
    fn safe(&self) -> [f64; 4] {
        let edge = (EDGE * self.unit).round();
        [
            self.insets[0] + edge,
            self.insets[1] + edge,
            self.extent[0] - self.insets[2] - edge,
            self.extent[1] - self.insets[3] - edge,
        ]
    }
}

/// What one node draws.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Draw {
    Plate(Plate, Option<Shadow>),
    Marks(Marks),
    Button {
        enabled: bool,
        /// The controls before and after it in its menu, by their numbers.
        near: [Option<u64>; 2],
        /// The part of the picture where it can be seen, while it scrolls.
        within: Option<[f64; 4]>,
    },
}

impl Draw {
    /// Rows of the sprite table it takes.
    fn rows(&self) -> usize {
        match self {
            Self::Plate(_, shadow) => 1 + usize::from(shadow.is_some()),
            Self::Marks(marks) => {
                marks.glyphs.len() + marks.shade.as_ref().map_or(0, |shade| shade.0.len())
            }
            Self::Button { .. } => 0,
        }
    }
}

/// One node: its box in output pixels, left, top, width and height.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Item {
    pub(super) key: Identity,
    pub(super) rect: [f64; 4],
    pub(super) draw: Draw,
}

/// One text as it was placed, for a report.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Line {
    pub(super) key: Identity,
    pub(super) text: String,
    pub(super) place: Place,
    pub(super) pixels: u32,
    pub(super) rect: [f64; 4],
    /// Whether something else of the interface stands on it, or it on a touch button.
    covered: bool,
    /// Whether it is part of a column that scrolls, where a player can bring it into sight.
    pub(super) scrolls: bool,
}

/// A whole interface, placed.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Placed {
    /// What stands over play.
    pub(super) items: Vec<Item>,
    /// The scrim and what stands on it, while a modal or a page is open.
    pub(super) over: Vec<Item>,
    pub(super) lines: Vec<Line>,
    /// The texts a player cannot read however small they were set: with a part outside the safe
    /// area, under another group, or past the last row an interface may draw.
    pub(super) cut: Vec<Line>,
    pub(super) grips: Vec<Grip>,
    /// The columns that scroll.
    pub(super) bands: Vec<Band>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct RunKey {
    text: String,
    face: usize,
    pixels: u32,
    width: u32,
    alignment: u8,
    tabular: bool,
}

/// The faces of a theme, the page their glyphs share and the runs lately laid out in them.
pub(super) struct Type {
    pub(super) atlas: Atlas,
    own: [bool; 2],
    runs: HashMap<RunKey, (bool, Arc<TextRun>)>,
}

/// How large and in which face a text is set.
#[derive(Clone, Copy)]
pub(super) struct Voice {
    pub(super) heading: bool,
    pub(super) pixels: u32,
}

pub(super) struct Set {
    face: usize,
    pixels: u32,
    run: Arc<TextRun>,
}

impl Set {
    pub(super) fn size(&self) -> [f64; 2] {
        self.run.size().map(f64::from)
    }
}

impl Type {
    pub(super) fn new(theme: &Theme) -> Result<Self, (&'static str, FaceError)> {
        const ROBOTO: &[u8] =
            include_bytes!("../../../../../assets/interface/Roboto-Regular.ttf.zlib");
        let roboto = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(ROBOTO, 1 << 20)
            .map_err(|_| ("the SDK's font", FaceError))?;
        let default = |bytes: Vec<u8>| Face::new(bytes).map_err(|error| ("the SDK's font", error));
        // Weight added to a face that has no heading of its own.
        let mut faces = vec![default(roboto.clone())?, default(roboto)?.heavier(0.02)];
        let read = |bytes: &'static [u8], name| Face::new(bytes).map_err(|error| (name, error));
        let own = [theme.font.is_some(), theme.font.or(theme.heading).is_some()];
        if let Some(font) = theme.font.or(theme.heading) {
            faces.push(read(font.0, "Theme::font")?);
            faces.push(match theme.heading {
                Some(heading) => read(heading.0, "Theme::heading_font")?,
                None => read(font.0, "Theme::font")?.heavier(0.02),
            });
        }
        Ok(Self {
            atlas: Atlas::new(faces),
            own,
            runs: HashMap::new(),
        })
    }

    /// The face that has every character of a text, the game's own first.
    fn face(&self, text: &str, heading: bool) -> usize {
        let (own, default) = if heading {
            (OWN_HEADING, HEADING)
        } else {
            (OWN_BODY, BODY)
        };
        let whole = |face: usize| {
            let face = self.atlas.face(face);
            text.chars().all(|ch| ch == '\n' || face.has(ch))
        };
        if self.own[usize::from(heading)] && whole(own) {
            own
        } else {
            default
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a column's width is a small positive number of pixels"
    )]
    pub(super) fn set(
        &mut self,
        text: &str,
        voice: Voice,
        width: f64,
        align: Align,
        tabular: bool,
    ) -> Set {
        let face = self.face(text, voice.heading);
        let pixels = voice.pixels;
        let key = RunKey {
            text: text.to_owned(),
            face,
            pixels,
            width: width.max(1.0) as u32,
            alignment: align as u8,
            tabular,
        };
        let options = FaceText {
            pixels,
            width: key.width,
            alignment: match align {
                Align::Left => Alignment::Left,
                Align::Center => Alignment::Centre,
                Align::Right => Alignment::Right,
            },
            tabular_digits: tabular,
            leading: if voice.heading { 0.0 } else { 0.16 },
            tracking: if voice.heading && pixels > 40 {
                -0.012
            } else {
                0.0
            },
        };
        let face_of = self.atlas.face(face);
        let entry = self
            .runs
            .entry(key)
            .or_insert_with(|| (true, Arc::new(TextRun::of_face(face_of, text, options))));
        entry.0 = true;
        Set {
            face,
            pixels,
            run: Arc::clone(&entry.1),
        }
    }

    /// Set text no wider than `width`, its lines of one length where they are centred: a last word
    /// alone on its line is what makes a title look unset. Nobody sees it at the end of a wall of
    /// text, which is dear to set again and again.
    fn balanced(
        &mut self,
        text: &str,
        voice: Voice,
        width: f64,
        align: Align,
        tabular: bool,
    ) -> Set {
        let set = self.set(text, voice, width, Align::Left, tabular);
        let [mut widest, height] = set.size();
        let lines = height / f64::from(voice.pixels);
        if align == Align::Center && lines > 1.6 && lines < 16.0 {
            let mut narrowest = widest / 2.0;
            while widest - narrowest > f64::from(voice.pixels) / 4.0 {
                let middle = f64::midpoint(narrowest, widest).round();
                let tried = self.set(text, voice, middle, Align::Left, tabular).size();
                if tried[1] > height || tried[0] > middle {
                    narrowest = middle;
                } else {
                    widest = middle;
                }
            }
        }
        self.set(text, voice, widest.ceil(), align, tabular)
    }

    pub(super) fn marks(&mut self, set: &Set, tint: [f32; 4], shade: bool) -> Marks {
        let light = 0.2126 * tint[0] + 0.7152 * tint[1] + 0.0722 * tint[2] > 0.2;
        Marks {
            glyphs: self.atlas.marks(set.face, set.pixels, &set.run, None),
            tint,
            // Dark letters are for a bright scene, which a dark shadow would only muddy.
            shade: (shade && light).then(|| {
                // Thin strokes need more under them than a banner's.
                let (depth, gain) = if set.face % 2 == HEADING {
                    (0.7, 3)
                } else {
                    (0.9, 6)
                };
                (
                    self.atlas.marks(set.face, set.pixels, &set.run, Some(gain)),
                    [0.0, 0.004, 0.012, depth * tint[3]],
                    (f64::from(set.pixels) / 24.0).round(),
                )
            }),
        }
    }

    /// Drop the runs the last layout did not use.
    pub(super) fn forget_unused(&mut self) {
        self.runs.retain(|_, (used, _)| std::mem::take(used));
    }
}

/// A finished column or part of one, placed from its own top left.
#[derive(Default)]
struct Block {
    size: [f64; 2],
    items: Vec<Item>,
    lines: Vec<Line>,
    grips: Vec<Grip>,
    band: Option<Band>,
    /// Where what scrolls of it begins and ends, if it has to.
    scrolls: Option<[f64; 2]>,
    /// How tall it is whatever is in it, for a menu whose pages change under one title.
    frame: Option<f64>,
}

impl Block {
    fn push(&mut self, key: Identity, rect: [f64; 4], draw: Draw) {
        self.items.push(Item { key, rect, draw });
    }

    /// Note a text that was pushed, for a report.
    fn say(&mut self, key: Identity, text: &str, place: Place, pixels: u32, rect: [f64; 4]) {
        self.lines.push(Line {
            key,
            text: text.to_owned(),
            place,
            pixels,
            rect,
            covered: false,
            scrolls: false,
        });
    }

    fn absorb(&mut self, other: Self, [x, y]: [f64; 2]) {
        let shift = |[left, top, width, height]: [f64; 4]| [left + x, top + y, width, height];
        self.items.extend(other.items.into_iter().map(|mut item| {
            if let Draw::Button { within, .. } = &mut item.draw {
                *within = within.map(shift);
            }
            Item {
                rect: shift(item.rect),
                ..item
            }
        }));
        self.lines.extend(other.lines.into_iter().map(|line| Line {
            rect: shift(line.rect),
            ..line
        }));
        let grips = other.grips.into_iter();
        self.grips.extend(grips.map(|grip| grip.shifted([x, y])));
        if let Some(mut band) = other.band {
            band.view = shift(band.view);
            self.band = Some(band);
        }
        if let Some([start, end]) = other.scrolls {
            // Of two parts in one column, the first keeps its top and the last its foot.
            let first = self.scrolls.map_or(start + y, |[first, _]| first);
            self.scrolls = Some([first, end + y]);
        }
        self.frame = other.frame.map(|tall| tall + y).or(self.frame);
    }
}

/// What stands on one line of a column.
enum Row<'a> {
    Text(usize, &'a str, Look),
    Bar(usize, f32),
    Prompts(Vec<(usize, &'a Prompt)>),
    Control(&'a Control, State),
}

/// Rows that share a panel, or stand together on the scene.
struct Section<'a> {
    panel: Option<[f32; 4]>,
    rows: Vec<Row<'a>>,
    /// The first row that stays in sight at the bottom.
    foot: Option<usize>,
}

/// Everything a layout reads.
#[derive(Clone, Copy)]
pub(super) struct Scene<'a> {
    pub(super) canvas: Canvas,
    pub(super) theme: &'a Theme,
    pub(super) groups: &'a [Group],
    pub(super) touch: Option<&'a TouchOverlay>,
    /// How each control is held, in the order described.
    pub(super) held: &'a [State],
    /// How far each column that scrolls has been scrolled, in output pixels.
    pub(super) scrolled: &'a HashMap<BandKey, f64>,
}

/// How a button looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    Idle,
    Focused,
    Pressed,
}

/// One group's column being set: its unit after any reduction, and its place among the groups.
#[derive(Clone, Copy)]
struct Column<'a> {
    theme: &'a Theme,
    unit: f64,
    group: usize,
    place: Place,
    /// Whether its texts are over the scene, and so need a shadow.
    bare: bool,
    /// The buttons of a pad that turn its pages, while its player holds one.
    turns: Option<&'a [Prompt; 2]>,
    /// How tall a menu with pages can be. All its pages are then of one size.
    framed: Option<f64>,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "interface lengths are small positive pixels"
)]
impl Column<'_> {
    fn px(&self, points: f64) -> f64 {
        (points * self.unit).round()
    }

    fn voice(&self, size: Size) -> Voice {
        Voice {
            heading: size.points() >= Size::Title.points(),
            pixels: self.px(size.points()).max(8.0) as u32,
        }
    }

    fn strong(&self, points: f64) -> Voice {
        Voice {
            heading: true,
            pixels: self.px(points).max(8.0) as u32,
        }
    }

    fn plain(&self, points: f64) -> Voice {
        Voice {
            heading: false,
            pixels: self.px(points).max(8.0) as u32,
        }
    }

    fn centred(&self) -> bool {
        matches!(
            self.place,
            Place::TopCenter
                | Place::Center
                | Place::BottomCenter
                | Place::Modal
                | Place::Page
                | Place::Cover
        )
    }

    fn border(&self) -> f32 {
        if self.theme.border_width > 0.0 {
            (f64::from(self.theme.border_width) * self.unit).max(1.0) as f32
        } else {
            0.0
        }
    }

    fn corner(&self) -> f32 {
        (f64::from(self.theme.corner) * self.unit) as f32
    }

    fn shadow(&self, points: f64, alpha: f32) -> Shadow {
        Shadow {
            blur: (points * self.unit) as f32,
            drop: (points * 0.3 * self.unit) as f32,
            tint: [0.0, 0.002, 0.008, alpha],
        }
    }

    /// A text at its size. A banner or a poster gives way to the picture's width first, down to a
    /// title's size.
    fn text(&self, kind: &mut Type, text: &str, look: &Look, width: f64) -> Set {
        let mut voice = self.voice(look.size);
        if look.size.display() {
            let natural = kind.set(text, voice, 1e6, Align::Left, look.tabular).size()[0];
            if natural > width {
                let fitted = (f64::from(voice.pixels) * width / natural).floor() as u32;
                voice.pixels = fitted.max(self.voice(Size::Title).pixels);
            }
        }
        kind.balanced(text, voice, width, look.align, look.tabular)
    }

    /// The caps a prompt's label is drawn on: four for WASD, one for most.
    fn caps(prompt: &Prompt) -> Vec<&str> {
        match prompt.label.as_str() {
            "WASD" => vec!["W", "A", "S", "D"],
            "Arrows" => vec!["←", "↑", "↓", "→"],
            "" => Vec::new(),
            label if prompt.glyph == Glyph::Key && label.len() > 1 => {
                label.split('/').filter(|part| !part.is_empty()).collect()
            }
            label => vec![label],
        }
    }

    /// How wide one cap has to be for its label.
    fn cap(&self, kind: &mut Type, label: &str) -> (Set, f64) {
        let set = kind.set(label, self.strong(14.0), 1e6, Align::Left, false);
        let across = self.px(27.0).max(set.size()[0] + 2.0 * self.px(8.0));
        (set, across)
    }

    /// How far a prompt's caps reach.
    fn reach(&self, kind: &mut Type, prompt: &Prompt) -> f64 {
        let gap = self.px(3.0);
        let caps = Self::caps(prompt).into_iter();
        (caps.map(|cap| self.cap(kind, cap).1 + gap).sum::<f64>() - gap).max(0.0)
    }

    /// One prompt: its caps, and its caption past `reach`.
    fn prompt(
        &self,
        kind: &mut Type,
        (element, prompt): (usize, &Prompt),
        reach: f64,
        width: f64,
    ) -> Block {
        let mut block = Block::default();
        let height = self.px(27.0);
        let lip = self.px(2.0).max(1.0);
        let key = |part: usize| Identity::Element(self.group, element, part);
        let mut x = 0.0;
        let mut part = 0;
        for cap in Self::caps(prompt) {
            let (set, across) = self.cap(kind, cap);
            let [wide, tall] = set.size();
            let radius = (6.0 * self.unit) as f32;
            let (face, ink) = match prompt.glyph {
                Glyph::Key => ([0.80, 0.85, 0.92, 1.0], [0.015, 0.024, 0.045, 1.0]),
                Glyph::Face(face) => (
                    [
                        [0.10, 0.42, 0.12, 1.0],
                        [0.62, 0.07, 0.06, 1.0],
                        [0.06, 0.22, 0.68, 1.0],
                        [0.62, 0.36, 0.02, 1.0],
                    ][usize::from(face) % 4],
                    [1.0; 4],
                ),
                Glyph::Pad => ([0.055, 0.07, 0.10, 1.0], [0.94, 0.97, 1.0, 1.0]),
            };
            let round = matches!(prompt.glyph, Glyph::Face(_));
            let radius = if round { height as f32 / 2.0 } else { radius };
            // The side of the cap shows under its face, so it reads as something to press.
            block.push(
                key(part),
                [x, lip, across, height],
                Draw::Plate(
                    Plate {
                        radius,
                        fill: [face[0] * 0.33, face[1] * 0.35, face[2] * 0.40, 1.0],
                        ..Plate::default()
                    },
                    self.bare.then(|| self.shadow(6.0, 0.4)),
                ),
            );
            block.push(
                key(part + 1),
                [x, 0.0, across, height],
                Draw::Plate(
                    Plate {
                        radius,
                        fill: face,
                        border: self.unit.max(1.0) as f32,
                        edge: [1.0, 1.0, 1.0, 0.35],
                        blur: 0.0,
                    },
                    None,
                ),
            );
            block.push(
                key(part + 2),
                [
                    x + ((across - wide) / 2.0).round(),
                    ((height - tall) / 2.0).round(),
                    wide,
                    tall,
                ],
                Draw::Marks(kind.marks(&set, ink, false)),
            );
            part += 3;
            x += across + self.px(3.0);
        }
        let caps = height + lip;
        block.size = [(x - self.px(3.0)).max(0.0), caps];
        if let Some(caption) = &prompt.caption {
            let start = reach.max(block.size[0]) + self.px(9.0);
            let room = (width - start).max(self.px(96.0));
            let set = kind.set(caption, self.plain(16.0), room, Align::Left, true);
            let [wide, tall] = set.size();
            let over = ((tall - caps) / 2.0).max(0.0).round();
            for item in &mut block.items {
                item.rect[1] += over;
            }
            let top = ((caps - tall) / 2.0).max(0.0).round();
            let rect = [start, top, wide, tall];
            let ink = linear(self.theme.ink);
            block.push(
                key(part),
                rect,
                Draw::Marks(kind.marks(&set, ink, self.bare)),
            );
            block.say(key(part), caption, self.place, set.pixels, rect);
            block.size = [start + wide, caps.max(tall)];
        }
        block
    }

    /// Prompts side by side where they are centred, wrapped into lines, and one under another at
    /// the sides, their captions in line.
    fn prompts(&self, kind: &mut Type, prompts: &[(usize, &Prompt)], width: f64) -> Block {
        let mut lines: Vec<(f64, f64, Vec<Block>)> = Vec::new();
        let apart = self.px(24.0);
        let widest = prompts
            .iter()
            .map(|(_, prompt)| self.reach(kind, prompt))
            .fold(0.0, f64::max);
        let reach = if self.centred() { 0.0 } else { widest };
        for &(element, prompt) in prompts {
            let block = self.prompt(kind, (element, prompt), reach, width);
            let [wide, tall] = block.size;
            match lines.last_mut() {
                Some(line) if self.centred() && line.0 + apart + wide <= width => {
                    line.0 += apart + wide;
                    line.1 = line.1.max(tall);
                    line.2.push(block);
                }
                _ => lines.push((wide, tall, vec![block])),
            }
        }
        let across = lines.iter().map(|line| line.0).fold(0.0, f64::max);
        let mut whole = Block::default();
        let mut y = 0.0;
        for (wide, tall, blocks) in lines {
            if y > 0.0 {
                y += self.px(8.0);
            }
            let mut x = if self.centred() {
                ((across - wide) / 2.0).round()
            } else {
                0.0
            };
            for block in blocks {
                let step = block.size[0] + apart;
                let down = ((tall - block.size[1]) / 2.0).round();
                whole.absorb(block, [x, y + down]);
                x += step;
            }
            y += tall;
        }
        whole.size = [across, y];
        whole
    }

    fn control(&self, kind: &mut Type, control: &Control, state: State, width: f64) -> Block {
        match &control.works {
            Works::Press => {}
            Works::Tabs(names, open) => {
                return self.tabs(kind, control, (names, *open), state, width);
            }
            _ => return self.value(kind, control, state, width),
        }
        let mut block = Block::default();
        let tinted = |[r, g, b, _]: [f32; 4], a: f32| [r, g, b, a];
        let tones = self.tones(control.enabled, state);
        let text = tones.text;
        let side = self.px(14.0);
        let room = (width - 2.0 * side).max(1.0);
        let card = control.detail.is_some();
        let align = if card { Align::Left } else { Align::Center };
        let label = kind.balanced(&control.label, self.strong(16.0), room, align, true);
        let detail = control
            .detail
            .as_ref()
            .map(|detail| kind.set(detail, self.plain(15.0), room, Align::Left, true));
        let mut rows = vec![(label, control.label.as_str(), text)];
        if let (Some(set), Some(detail)) = (detail, &control.detail) {
            // Dark letters on the accent fade sooner than pale ones on a panel.
            let chosen = matches!(state, State::Focused | State::Pressed);
            let faint = if chosen { 0.88 } else { 0.72 };
            rows.push((set, detail, tinted(text, text[3] * faint)));
        }
        let gap = self.px(2.0);
        let tall =
            rows.iter().map(|row| row.0.size()[1]).sum::<f64>() + if card { gap } else { 0.0 };
        let height = (tall + 2.0 * self.px(if card { 11.0 } else { 8.0 })).max(self.px(44.0));
        let key = |part: u8| Identity::Control(control.id, part);
        self.plate(&mut block, control, &tones, [width, height]);
        let mut y = ((height - tall) / 2.0).round();
        for (part, (set, value, tint)) in rows.into_iter().enumerate() {
            let [wide, high] = set.size();
            let x = if card {
                side
            } else {
                ((width - wide) / 2.0).round()
            };
            let rect = [x, y, wide, high];
            let key = key(2 + u8::try_from(part).unwrap_or(0));
            block.push(key, rect, Draw::Marks(kind.marks(&set, tint, false)));
            block.say(key, value, self.place, set.pixels, rect);
            y += high + gap;
        }
        block.size = [width, height];
        block
    }

    /// Space between two rows, more where one kind of thing ends and another begins.
    fn gap(&self, before: &Row<'_>, after: &Row<'_>) -> f64 {
        let page = self.place == Place::Page;
        self.px(match (before, after) {
            (Row::Control(..), Row::Control(..)) => 8.0,
            (_, Row::Control(..)) | (Row::Control(..), _) if page => 30.0,
            // A small line is the heading of what follows it.
            (Row::Text(_, _, look), Row::Control(..)) if look.size == Size::Small => 6.0,
            (_, Row::Control(..)) | (Row::Control(..), _) => 16.0,
            (Row::Text(_, _, look), Row::Text(..)) if look.size.display() => 6.0,
            (Row::Text(_, _, look), Row::Text(..)) if look.size == Size::Title => 6.0,
            (Row::Text(..), Row::Text(..)) => 3.0,
            _ => 9.0,
        })
    }

    fn row(&self, kind: &mut Type, row: &Row<'_>, width: f64) -> Block {
        let mut block = Block::default();
        match row {
            Row::Text(element, text, look) => {
                let set = self.text(kind, text, look, width);
                let [wide, tall] = set.size();
                let x = match look.align {
                    Align::Left => 0.0,
                    Align::Center => ((width - wide) / 2.0).round(),
                    Align::Right => width - wide,
                };
                let rect = [x, 0.0, wide, tall];
                if look.paints(text) {
                    let marks = kind.marks(&set, look.tint(), self.bare || look.panel.is_none());
                    let key = Identity::Element(self.group, *element, 0);
                    block.push(key, rect, Draw::Marks(marks));
                    block.say(key, text, self.place, set.pixels, rect);
                }
                block.size = [width, tall];
            }
            Row::Bar(element, fraction) => {
                let height = self.px(9.0).max(3.0);
                let radius = (height / 2.0) as f32;
                let ink = linear(self.theme.ink);
                let bar = |fill| Plate {
                    radius,
                    fill,
                    ..Plate::default()
                };
                let track = if self.bare && self.place != Place::Cover {
                    [0.0, 0.004, 0.012, 0.6]
                } else {
                    [ink[0], ink[1], ink[2], 0.13]
                };
                let key = |part| Identity::Element(self.group, *element, part);
                block.push(
                    key(0),
                    [0.0, 0.0, width, height],
                    Draw::Plate(bar(track), None),
                );
                if *fraction > 0.0 {
                    // Even a last sliver of health is a whole dot.
                    let wide = (width * f64::from(*fraction)).round().max(height);
                    let fill = linear(self.theme.accent);
                    block.push(
                        key(1),
                        [0.0, 0.0, wide, height],
                        Draw::Plate(bar(fill), None),
                    );
                }
                block.size = [width, height];
            }
            Row::Prompts(prompts) => {
                let set = self.prompts(kind, prompts, width);
                let [wide, tall] = set.size;
                let x = match self.place {
                    _ if self.centred() => ((width - wide) / 2.0).round(),
                    Place::TopRight | Place::Right | Place::BottomRight => width - wide,
                    _ => 0.0,
                };
                block.absorb(set, [x, 0.0]);
                block.size = [width, tall];
            }
            Row::Control(control, state) => {
                let wide = if self.place == Place::Page && control.works == Works::Press {
                    self.px(PAGE_BUTTON).min(width)
                } else {
                    width
                };
                let set = self.control(kind, control, *state, wide);
                let tall = set.size[1];
                block.absorb(set, [((width - wide) / 2.0).round(), 0.0]);
                block.size = [width, tall];
            }
        }
        block
    }

    /// The width a row asks for, given the most it may have.
    fn natural(&self, kind: &mut Type, row: &Row<'_>, most: f64) -> f64 {
        match row {
            Row::Text(_, text, look) => {
                // A display line may be as wide as the picture, other text keeps to the measure.
                let limit = if look.size.display() {
                    most
                } else {
                    most.min(self.px(MEASURE))
                };
                self.text(kind, text, look, limit).size()[0]
            }
            Row::Bar(..) => self.px(BAR),
            Row::Prompts(prompts) => self.prompts(kind, prompts, most).size[0],
            Row::Control(control, _) if control.works != Works::Press => {
                self.value_natural(kind, control)
            }
            Row::Control(..) if self.place == Place::Page => self.px(PAGE_BUTTON),
            Row::Control(control, _) => {
                let label = kind.set(&control.label, self.strong(16.0), 1e6, Align::Left, true);
                let detail = control.detail.as_ref().map_or(0.0, |detail| {
                    kind.set(detail, self.plain(15.0), 1e6, Align::Left, true)
                        .size()[0]
                });
                // A menu's buttons are as wide as a menu; one among a status display is not.
                let least = self.px(match self.place {
                    Place::Modal => 292.0,
                    Place::Center => 232.0,
                    _ => 112.0,
                });
                (label.size()[0].max(detail) + 2.0 * self.px(14.0))
                    .clamp(least, self.px(400.0).max(least))
            }
        }
        .min(most)
    }

    fn section(&self, kind: &mut Type, index: usize, section: &Section<'_>, most: f64) -> Block {
        let modal = self.place == Place::Modal;
        let padding = if section.panel.is_some() {
            let points = f64::from(self.theme.padding) * if modal { 1.7 } else { 1.0 };
            [
                self.px(points),
                self.px(points * if modal { 0.95 } else { 0.7 }),
            ]
        } else {
            [0.0; 2]
        };
        let most = (most - 2.0 * padding[0]).max(1.0);
        let width = if self.framed.is_some() {
            most.min(self.px(FRAME[0])).floor()
        } else {
            let rows = section.rows.iter();
            rows.map(|row| self.natural(kind, row, most))
                .fold(0.0, f64::max)
                .ceil()
        };
        let mut inside = Block::default();
        let mut y = 0.0;
        // A title and the names of a menu's pages stay where they are over what scrolls.
        let head = (self.place.exclusive() && index == 0).then(|| section.head());
        let (rows, foot) = section
            .rows
            .split_at(section.foot.unwrap_or(section.rows.len()));
        let mut start = 0.0;
        for (at, row) in rows.iter().enumerate() {
            if at > 0 {
                y += self.gap(&rows[at - 1], row);
            }
            if head == Some(at) {
                start = y;
            }
            let block = self.row(kind, row, width);
            let tall = block.size[1];
            inside.absorb(block, [0.0, y]);
            y += tall;
        }
        inside.scrolls = Some([start, y]);
        if let Some(first) = foot.first() {
            let foot = self.foot(kind, foot, width);
            let apart = rows.last().map_or(0.0, |last| self.gap(last, first));
            let apart = apart.max(self.px(16.0));
            if let Some(room) = self.framed {
                // Whole rows stand in it, so that none is cut where it begins or ends.
                let still = start + apart + foot.size[1] + 2.0 * padding[1];
                let (between, row) = (self.px(8.0), self.px(44.0) + self.px(8.0));
                let count = ((room - still + between) / row).floor().max(1.0);
                let page = count * row - between;
                inside.frame = Some(still + page - 2.0 * padding[1]);
                y = y.max(start + page);
            }
            y += apart;
            let tall = foot.size[1];
            inside.absorb(foot, [0.0, y]);
            y += tall;
        }
        let size = [width + 2.0 * padding[0], y + 2.0 * padding[1]];
        let mut whole = Block::default();
        if let Some(mut fill) = section.panel
            && fill[3] > 0.0
        {
            if modal {
                // Whoever reads a menu has stopped looking at the scene.
                fill[3] = 1.0 - 0.1 * (1.0 - fill[3]);
            }
            let edge = linear(self.theme.border);
            // A panel that fades takes its border and shadow with it.
            let strength = (fill[3] / linear(self.theme.panel)[3].max(0.01)).min(1.0);
            whole.push(
                Identity::Panel(self.group, index),
                [0.0, 0.0, size[0], size[1]],
                Draw::Plate(
                    Plate {
                        radius: if modal {
                            1.6 * self.corner()
                        } else {
                            self.corner()
                        }
                        .min(size[1] as f32 / 2.0),
                        fill,
                        border: self.border(),
                        edge: [edge[0], edge[1], edge[2], edge[3] * strength],
                        blur: 0.0,
                    },
                    Some(self.shadow(if modal { 36.0 } else { 14.0 }, 0.34 * strength)),
                ),
            );
        }
        whole.absorb(inside, padding);
        whole.frame = whole.frame.map(|tall| tall + padding[1]);
        whole.size = size;
        whole
    }

    /// What stays at the bottom of a menu: its buttons side by side where their words fit.
    fn foot(&self, kind: &mut Type, rows: &[Row<'_>], width: f64) -> Block {
        let between = self.px(8.0);
        let each = ((width + between) / rows.len() as f64 - between).floor();
        let beside = rows.iter().all(|row| {
            matches!(row, Row::Control(control, _) if control.works == Works::Press && {
                let label = kind.set(&control.label, self.strong(16.0), 1e6, Align::Left, true);
                label.size()[0] + 2.0 * self.px(12.0) <= each
            })
        });
        let mut whole = Block::default();
        let [mut x, mut y, mut tall] = [0.0; 3];
        for (at, row) in rows.iter().enumerate() {
            if at > 0 && !beside {
                y += self.gap(&rows[at - 1], row);
            }
            let block = self.row(kind, row, if beside { each } else { width });
            let high = block.size[1];
            whole.absorb(block, [x, y]);
            tall = f64::max(tall, y + high);
            if beside {
                x += each + between;
            } else {
                y += high;
            }
        }
        whole.size = [width, tall];
        whole
    }
}

impl Section<'_> {
    /// The first row under the title and the names of a menu's pages.
    fn head(&self) -> usize {
        let title = matches!(self.rows.first(), Some(Row::Text(_, _, look)) if look.size.points() >= Size::Title.points());
        let after = usize::from(title);
        let tabs = matches!(self.rows.get(after), Some(Row::Control(control, _)) if matches!(control.works, Works::Tabs(..)));
        after + usize::from(tabs)
    }
}

/// How the controls of one group and those after it are held.
fn held<'a>(scene: &Scene<'a>, index: usize) -> &'a [State] {
    let before = scene.groups[..index]
        .iter()
        .flat_map(|group| &group.elements)
        .filter(|element| matches!(element, Element::Control(_)))
        .count();
    &scene.held[before..]
}

/// Split a group into runs of rows on the same panel.
fn sections<'a>(group: &'a Group, theme: &Theme, held: &[State]) -> Vec<Section<'a>> {
    let mut held = held.iter().copied();
    let setting = group.setting(theme);
    let shared = (!setting.bare).then(|| linear(theme.panel));
    let mut sections: Vec<Section<'a>> = Vec::new();
    for (index, element) in group.elements.iter().enumerate() {
        let (panel, row) = match element {
            Element::Text(text, rank, style) => {
                let look = Look::of(style.as_ref(), *rank, setting);
                // A modal is one panel, whatever its texts say.
                let panel = if group.place == Place::Modal {
                    shared
                } else {
                    look.panel_tint()
                };
                (panel, Row::Text(index, text, look))
            }
            Element::Bar(fraction) => (shared, Row::Bar(index, *fraction)),
            Element::Prompt(prompt) => (shared, Row::Prompts(vec![(index, prompt)])),
            Element::Control(control) => (
                shared,
                Row::Control(control, held.next().unwrap_or(State::Idle)),
            ),
        };
        let bits = |panel: Option<[f32; 4]>| panel.map(|tint| tint.map(f32::to_bits));
        match sections.last_mut() {
            Some(last) if bits(last.panel) == bits(panel) => match (last.rows.last_mut(), row) {
                (Some(Row::Prompts(before)), Row::Prompts(more)) => before.extend(more),
                (_, row) => last.rows.push(row),
            },
            _ => sections.push(Section {
                panel,
                rows: vec![row],
                foot: None,
            }),
        }
        if group.foot == Some(index)
            && let Some(last) = sections.last_mut()
        {
            last.foot = Some(last.rows.len() - 1);
        }
    }
    sections
}

/// Whether anything of a group is drawn: a line faded to nothing keeps no room.
fn seen(group: &Group, theme: &Theme) -> bool {
    let setting = group.setting(theme);
    group.elements.iter().any(|element| match element {
        Element::Text(text, rank, style) => Look::of(style.as_ref(), *rank, setting).paints(text),
        _ => true,
    })
}

/// The groups of one place, one under another in the order they were described, at the first of
/// these sizes that fits, or the last. A menu too tall for all of them scrolls at its full size.
fn stack(
    kind: &mut Type,
    scene: &Scene<'_>,
    place: Place,
    [most, tall]: [f64; 2],
    sizes: &[f64],
) -> Option<Block> {
    let groups: Vec<_> = scene
        .groups
        .iter()
        .enumerate()
        .filter(|(_, group)| group.place == place && seen(group, scene.theme))
        .collect();
    if groups.is_empty() {
        return None;
    }
    let mut whole = Block::default();
    // Every page of a menu keeps one size, of its frame and of its words.
    let pages = groups.iter().any(|(_, group)| has_pages(group));
    for reduced in &sizes[..if pages { 1 } else { sizes.len() }] {
        let unit = scene.canvas.unit * reduced;
        whole = column(kind, scene, &groups, unit, [most, tall]);
        if whole.size[1] <= whole.frame.unwrap_or(tall) {
            return Some(whole);
        }
    }
    if place.exclusive() {
        let unit = scene.canvas.unit;
        let natural = column(kind, scene, &groups, unit, [most, tall]);
        let tall = natural.frame.unwrap_or(tall);
        whole = scrolled(scene, natural, &groups, unit, tall);
    }
    Some(whole)
}

/// Whether it is the game's menu with pages to turn.
fn has_pages(group: &Group) -> bool {
    let tabs = |element: &Element| matches!(element, Element::Control(control) if matches!(control.works, Works::Tabs(..)));
    group.menu && group.elements.iter().any(tabs)
}

/// Hold a column of these groups to `tall`, scrolled as far as its player has it.
fn scrolled(
    scene: &Scene<'_>,
    column: Block,
    groups: &[(usize, &Group)],
    unit: f64,
    tall: f64,
) -> Block {
    let key = scroll::key(groups[0].1.place, groups);
    let at = scene.scrolled.get(&key).copied().unwrap_or(0.0);
    column.scroll(key, tall, at, unit, linear(scene.theme.ink))
}

/// These groups one under another, with a point `unit` pixels long.
fn column(
    kind: &mut Type,
    scene: &Scene<'_>,
    groups: &[(usize, &Group)],
    unit: f64,
    [most, tall]: [f64; 2],
) -> Block {
    let mut blocks = Vec::new();
    for &(index, group) in groups {
        let column = Column {
            theme: scene.theme,
            unit,
            group: index,
            place: group.place,
            bare: group.setting(scene.theme).bare,
            turns: group.turns.as_ref(),
            framed: has_pages(group).then(|| tall.min((FRAME[1] * unit).round())),
        };
        for (at, section) in sections(group, scene.theme, held(scene, index))
            .iter()
            .enumerate()
        {
            blocks.push((group.place, column.section(kind, at, section, most.floor())));
        }
    }
    let width = blocks
        .iter()
        .map(|(_, block)| block.size[0])
        .fold(0.0, f64::max);
    let mut whole = Block::default();
    let mut y = 0.0;
    for (at, (place, block)) in blocks.into_iter().enumerate() {
        if at > 0 {
            y += (BETWEEN * unit).round();
        }
        let [wide, high] = block.size;
        let x = match across(place) {
            Across::Left => 0.0,
            Across::Centre => ((width - wide) / 2.0).round(),
            Across::Right => width - wide,
        };
        whole.absorb(block, [x, y]);
        y += high;
    }
    whole.size = [width, y];
    whole
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Across {
    Left,
    Centre,
    Right,
}

const fn across(place: Place) -> Across {
    match place {
        Place::TopLeft | Place::Left | Place::BottomLeft => Across::Left,
        Place::TopRight | Place::Right | Place::BottomRight => Across::Right,
        _ => Across::Centre,
    }
}

/// Place a whole interface.
pub(super) fn place(kind: &mut Type, scene: &Scene<'_>) -> Placed {
    let mut canvas = scene.canvas;
    loop {
        let placed = place_on(kind, scene, canvas);
        if !kind.atlas.full() {
            kind.forget_unused();
            return placed;
        }
        // The page holds letters no longer on the screen. Start it again with only these.
        kind.atlas.restart();
        let placed = place_on(kind, scene, canvas);
        if !kind.atlas.full() || canvas.unit < 1.0 {
            kind.forget_unused();
            return placed;
        }
        // More different letters than a page holds this large. Smaller ones beat missing ones.
        canvas.unit = (canvas.unit * 12.0).round() / 16.0;
        kind.atlas.restart();
    }
}

fn place_on(kind: &mut Type, scene: &Scene<'_>, canvas: Canvas) -> Placed {
    let mut placed = Placed::default();
    let scene = &Scene { canvas, ..*scene };
    let [left, top, right, bottom] = canvas.safe();
    let room = [(right - left).max(1.0), (bottom - top).max(1.0)];
    let buttons = touch(kind, scene, &mut placed);
    // Groups that would cover each other are all set smaller, together, and at last have a part
    // of the picture each to scroll in.
    let mut play = (Block::default(), true);
    for from in 0..REDUCED.len() {
        if play.1 {
            play = around(kind, scene, &buttons, from);
        }
    }
    let play = if play.1 {
        lanes::share(kind, scene, &buttons)
    } else {
        vec![play.0]
    };
    for block in play {
        placed.take(block, false);
    }
    let has = |place| scene.groups.iter().any(|group| group.place == place);
    let (page, cover) = (has(Place::Page), has(Place::Cover));
    if page || cover || has(Place::Modal) {
        let [red, green, blue, _] = linear(scene.theme.panel);
        placed.over.push(Item {
            key: Identity::Scrim,
            rect: [0.0, 0.0, canvas.extent[0], canvas.extent[1]],
            draw: Draw::Plate(
                Plate {
                    fill: if cover {
                        [red, green, blue, 1.0]
                    } else {
                        [0.004, 0.008, 0.018, if page { 0.46 } else { 0.6 }]
                    },
                    ..Plate::default()
                },
                None,
            ),
        });
        for place in [Place::Page, Place::Modal, Place::Cover] {
            let sizes = &REDUCED[..MENU_REDUCED];
            let Some(block) = stack(kind, scene, place, room, sizes) else {
                continue;
            };
            let [wide, tall] = block.size;
            let mut set = Block::default();
            set.absorb(
                block,
                [
                    left + ((room[0] - wide) / 2.0).round(),
                    top + ((room[1] - tall) / 2.0).round(),
                ],
            );
            placed.take(set, true);
        }
        in_a_column(&mut placed.over);
    }
    let mut rows = 0;
    let past: Vec<_> = placed
        .items
        .iter()
        .chain(&placed.over)
        .filter(|item| {
            rows += item.draw.rows();
            rows > super::ROWS as usize
        })
        .map(|item| item.key)
        .collect();
    let [left, top, right, bottom] = canvas.insets;
    let clear = [
        left,
        top,
        canvas.extent[0] - right,
        canvas.extent[1] - bottom,
    ];
    placed.cut = placed
        .lines
        .iter()
        .filter(|line| {
            let [x, y, wide, tall] = line.rect;
            let outside =
                x < clear[0] || y < clear[1] || x + wide > clear[2] || y + tall > clear[3];
            // A menu follows its keys and its pad. Lists over play move for a pointer alone.
            if line.scrolls {
                let seen = placed.bands.iter().any(|band| {
                    let [_, from, _, high] = band.view;
                    band.key.0 == line.place && y >= from - 1.0 && y + tall <= from + high + 1.0
                });
                return !line.place.exclusive() && !seen;
            }
            outside || line.covered || past.contains(&line.key)
        })
        .cloned()
        .collect();
    placed
}

impl Placed {
    fn take(&mut self, block: Block, over: bool) {
        let items = if over {
            &mut self.over
        } else {
            &mut self.items
        };
        items.extend(block.items);
        self.lines.extend(block.lines);
        self.grips.extend(block.grips);
        self.bands.extend(block.band);
    }
}

/// Have up and down go through a menu's controls in the order they stand, those out of sight too.
fn in_a_column(items: &mut [Item]) {
    let controls: Vec<_> = items
        .iter()
        .filter_map(|item| match (item.key, &item.draw) {
            (Identity::Control(id, 0), Draw::Button { enabled: true, .. }) => Some(id),
            _ => None,
        })
        .collect();
    for item in items {
        if let (Identity::Control(id, 0), Draw::Button { near, .. }) = (item.key, &mut item.draw)
            && let Some(at) = controls.iter().position(|other| *other == id)
        {
            let before = at.checked_sub(1).map(|before| controls[before]);
            *near = [before, controls.get(at + 1).copied()];
        }
    }
}

const PLACES: [Place; 9] = [
    Place::TopLeft,
    Place::TopCenter,
    Place::TopRight,
    Place::Left,
    Place::Center,
    Place::Right,
    Place::BottomLeft,
    Place::BottomCenter,
    Place::BottomRight,
];
/// The order in which `PLACES` find room: a corner stays where it is, and what stands between
/// others moves out of their way.
const SETTLED: [usize; 9] = [0, 2, 6, 8, 1, 7, 3, 5, 4];

/// Whether two boxes, left, top, width and height, share a part.
fn meet(a: [f64; 4], b: [f64; 4]) -> bool {
    (0..2).all(|axis| a[axis] < b[axis] + b[axis + 2] && b[axis] < a[axis] + a[axis + 2])
}

/// The groups at the edges and in the middle of the picture, each in its place or moved up or down
/// from it past what is there already, and whether one found no room at this size.
fn around(kind: &mut Type, scene: &Scene<'_>, buttons: &[[f64; 4]], from: usize) -> (Block, bool) {
    let canvas = Canvas {
        unit: scene.canvas.unit * REDUCED[from],
        ..scene.canvas
    };
    let [left, top, right, bottom] = canvas.safe();
    let room = [(right - left).max(1.0), (bottom - top).max(1.0)];
    let between = (BETWEEN * canvas.unit).round();
    let wanted = |place: Place| scene.groups.iter().any(|group| group.place == place);
    // A thumb's buttons stay free.
    let mut taken = buttons.to_vec();
    let mut crowded = false;
    let mut settled: [Option<(Block, [f64; 2])>; 9] = Default::default();
    for at in SETTLED {
        let row = at / 3 * 3;
        // Groups at both sides share the width between them.
        let shared = at % 3 != 1 && wanted(PLACES[row]) && wanted(PLACES[row + 2]);
        let most = if shared {
            (room[0] - between) / 2.0
        } else {
            room[0]
        };
        let sizes = &REDUCED[from..];
        let Some(block) = stack(kind, scene, PLACES[at], [most, room[1]], sizes) else {
            continue;
        };
        let [wide, tall] = block.size;
        crowded |= tall > room[1];
        let x = match at % 3 {
            0 => left,
            1 => left + ((room[0] - wide) / 2.0).round(),
            _ => right - wide,
        }
        .round();
        let own = match at / 3 {
            0 => top,
            1 => top + ((room[1] - tall) / 2.0).round(),
            _ => bottom - tall,
        }
        .round();
        let free = |y: f64| {
            // Two halves of a width may round toward each other by a pixel.
            let side = (between - 1.0).max(0.0);
            let around = [
                x - side,
                y - between,
                wide + 2.0 * side,
                tall + 2.0 * between,
            ];
            !taken.iter().any(|other| meet(around, *other))
        };
        let past = taken
            .iter()
            .flat_map(|[_, y, _, height]| {
                [(y - between - tall).floor(), (y + height + between).ceil()]
            })
            .filter(|y| *y >= top && y + tall <= bottom);
        let y = std::iter::once(own)
            .chain(past)
            .filter(|y| free(*y))
            // Below where there is room, so a message does not jump about as what is beside it
            // grows, and above only where there is none.
            .min_by(|a, b| {
                let far = |y: f64| (y - own).abs();
                (*a < own)
                    .cmp(&(*b < own))
                    .then(far(*a).total_cmp(&far(*b)))
            });
        crowded |= y.is_none();
        let y = y.unwrap_or(own);
        taken.push([x, y, wide, tall]);
        settled[at] = Some((block, [x, y]));
    }
    let mut whole = Block::default();
    for (block, at) in settled.into_iter().flatten() {
        let before = whole.lines.len();
        let drawn = whole.items.len();
        whole.absorb(block, at);
        let (under, new) = whole.lines.split_at_mut(before);
        for line in under {
            line.covered |= whole.items[drawn..]
                .iter()
                .any(|item| meet(item.rect, line.rect));
        }
        for line in new {
            line.covered = buttons.iter().any(|button| meet(*button, line.rect));
        }
    }
    (whole, crowded)
}

/// The virtual stick and buttons, and the boxes the buttons keep.
fn touch(kind: &mut Type, scene: &Scene<'_>, placed: &mut Placed) -> Vec<[f64; 4]> {
    let Some(overlay) = scene.touch else {
        return Vec::new();
    };
    let point = scene.canvas.touch;
    let mut disc = |key, center: [f32; 2], radius: f64, fill, edge, border: f64| {
        let [x, y] = center.map(|at| f64::from(at) * point);
        let radius = radius * point;
        placed.items.push(Item {
            key,
            rect: [x - radius, y - radius, 2.0 * radius, 2.0 * radius].map(f64::round),
            draw: Draw::Plate(
                Plate {
                    radius: length(radius),
                    fill,
                    border: length(border * point),
                    edge,
                    blur: 0.0,
                },
                None,
            ),
        });
    };
    if let Some(stick) = overlay.stick {
        let radius = f64::from(stick.radius);
        disc(
            Identity::TouchStick(0),
            stick.center,
            radius,
            [0.003, 0.010, 0.025, 0.45],
            [0.70, 0.87, 1.0, 0.75],
            2.0,
        );
        disc(
            Identity::TouchStick(1),
            [0, 1].map(|axis| stick.center[axis] + stick.knob[axis]),
            radius * 0.44,
            [0.90, 0.95, 1.0, 0.9],
            [1.0, 1.0, 1.0, 1.0],
            1.0,
        );
    }
    let mut boxes = Vec::new();
    for (index, button) in overlay.buttons.iter().enumerate() {
        let radius = f64::from(button.radius);
        let (fill, edge) = if button.pressed {
            ([0.70, 0.85, 1.0, 0.85], [1.0; 4])
        } else {
            ([0.003, 0.010, 0.025, 0.62], [0.70, 0.87, 1.0, 0.75])
        };
        disc(
            Identity::TouchButton(index, 0),
            button.center,
            radius,
            fill,
            edge,
            2.0,
        );
        let [x, y] = button.center.map(|at| f64::from(at) * point);
        let reach = radius * point;
        boxes.push([x - reach, y - reach, 2.0 * reach, 2.0 * reach]);
    }
    for (index, button) in overlay.buttons.iter().enumerate() {
        let [x, y] = button.center.map(|at| f64::from(at) * point);
        let inside = (2.0 * f64::from(button.radius) - 8.0) * point;
        let mut voice = Voice {
            heading: true,
            pixels: pixels(14.0 * point),
        };
        let wide = kind
            .set(button.label, voice, 1e6, Align::Left, false)
            .size()[0];
        if wide > inside {
            voice.pixels = pixels(14.0 * point * inside / wide);
        }
        let set = kind.set(button.label, voice, 1e6, Align::Left, false);
        let [wide, tall] = set.size();
        let ink = if button.pressed {
            [0.01, 0.02, 0.04, 1.0]
        } else {
            [0.94, 0.97, 1.0, 1.0]
        };
        placed.items.push(Item {
            key: Identity::TouchButton(index, 1),
            rect: [
                (x - wide / 2.0).round(),
                (y - tall / 2.0).round(),
                wide,
                tall,
            ],
            draw: Draw::Marks(kind.marks(&set, ink, false)),
        });
    }
    boxes
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a control's radius in output pixels fits f32"
)]
fn length(pixels: f64) -> f32 {
    pixels as f32
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a label's size is a small positive number of pixels"
)]
fn pixels(size: f64) -> u32 {
    size.round().max(8.0) as u32
}
