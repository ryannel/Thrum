//! Where everything in the interface stands, in whole output pixels.
//!
//! A frame function says what is on the screen, in which of nine places or at one of its own, and
//! what stands beside what. This decides the rest: how large a point is on this picture, how wide a
//! column has to be, where a line breaks, what stands on a panel and what on the scene, and what
//! moves aside when two places meet. A line takes the width it needs up to [`MEASURE`], and nothing
//! is ever shortened: a column that is too tall is set a little smaller and then scrolls, and what
//! still stands under another is named in [`Placed::cut`].

use std::{collections::HashMap, sync::Arc};

use thrum_ui::{Alignment, Atlas, Face, FaceError, FaceText, Marks, Plate, Shadow, Span, TextRun};

use crate::{
    Size, SpriteAsset, Theme,
    frame::{
        touch::TouchOverlay,
        ui::{
            Align, Bar, Control, Element, Glyph, Group, Kind, Look, Nest, Picture, Place, Prompt,
            Setting, Skin, Words, Works, linear,
        },
    },
};

use super::{Identity, art::Art};

mod cells;
mod chart;
mod lanes;
mod nest;
mod scroll;
mod values;
mod ways;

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
    pub(super) fn safe(&self) -> [f64; 4] {
        let edge = (EDGE * self.unit).round();
        [
            self.insets[0] + edge,
            self.insets[1] + edge,
            self.extent[0] - self.insets[2] - edge,
            self.extent[1] - self.insets[3] - edge,
        ]
    }
}

/// What one item draws.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Draw {
    Plate(Plate, Option<Shadow>),
    Marks(Marks),
    /// A picture over its box, turned about its middle.
    Picture {
        asset: SpriteAsset,
        tint: [f32; 4],
        turned: f32,
    },
    /// A picture round its box: so many texels of its edge, so many pixels wide.
    Frame {
        asset: SpriteAsset,
        tint: [f32; 4],
        edge: [f32; 2],
    },
    Button {
        enabled: bool,
        /// The part of the picture where it can be seen, while it scrolls.
        within: Option<[f64; 4]>,
    },
}

impl Draw {
    /// Rows of the sprite table it takes.
    pub(super) fn rows(&self) -> usize {
        match self {
            Self::Plate(_, shadow) => 1 + usize::from(shadow.is_some()),
            Self::Marks(marks) => {
                marks.glyphs.len() + marks.shade.as_ref().map_or(0, |shade| shade.0.len())
            }
            Self::Picture { .. } | Self::Frame { .. } => 1,
            Self::Button { .. } => 0,
        }
    }
}

/// A box that something is drawn inside of, left, top, width and height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Clip {
    pub(super) rect: [f64; 4],
    pub(super) radius: f64,
    /// Over how many pixels inside its edge what it holds fades.
    pub(super) fade: f64,
}

/// What the boxes an item is in do to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shown {
    pub(super) clip: Option<Clip>,
    pub(super) alpha: f32,
    /// How many times as large it is drawn, and where that puts it: a point of the layout is drawn
    /// at `grown` times itself, and `shift` from there.
    pub(super) grown: f64,
    pub(super) shift: [f64; 2],
}

impl Default for Shown {
    fn default() -> Self {
        Self {
            clip: None,
            alpha: 1.0,
            grown: 1.0,
            shift: [0.0; 2],
        }
    }
}

/// One thing to draw or to press: its box in output pixels, left, top, width and height.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Item {
    pub(super) key: Identity,
    pub(super) rect: [f64; 4],
    pub(super) draw: Draw,
    pub(super) shown: Shown,
}

impl Item {
    pub(super) fn new(key: Identity, rect: [f64; 4], draw: Draw) -> Self {
        Self {
            key,
            rect,
            draw,
            shown: Shown::default(),
        }
    }

    /// The box as a player sees it, larger or smaller than it was laid out.
    pub(super) fn seen(&self) -> [f64; 4] {
        let Shown { grown, shift, .. } = self.shown;
        let [x, y, wide, high] = self.rect;
        [
            x.mul_add(grown, shift[0]),
            y.mul_add(grown, shift[1]),
            wide * grown,
            high * grown,
        ]
    }

    fn shifted(mut self, [x, y]: [f64; 2]) -> Self {
        let shift = |[left, top, width, height]: [f64; 4]| [left + x, top + y, width, height];
        self.rect = shift(self.rect);
        if let Draw::Button { within, .. } = &mut self.draw {
            *within = within.map(shift);
        }
        let shown = &mut self.shown;
        if let Some(clip) = &mut shown.clip {
            clip.rect = shift(clip.rect);
        }
        shown.shift = [
            x.mul_add(1.0 - shown.grown, shown.shift[0]),
            y.mul_add(1.0 - shown.grown, shown.shift[1]),
        ];
        self
    }

    /// Draw only what is inside this, too.
    fn clipped(&mut self, clip: Clip) {
        let Some(old) = self.shown.clip else {
            self.shown.clip = Some(clip);
            return;
        };
        let end = |[x, y, wide, high]: [f64; 4]| [x + wide, y + high];
        let (outer, inner) = (end(clip.rect), end(old.rect));
        let low = [0, 1].map(|axis| clip.rect[axis].max(old.rect[axis]));
        let high = [0, 1].map(|axis| outer[axis].min(inner[axis]).max(low[axis]));
        let rect = [low[0], low[1], high[0] - low[0], high[1] - low[1]];
        // One that is whole keeps its corners.
        self.shown.clip = Some(if rect.map(f64::to_bits) == old.rect.map(f64::to_bits) {
            old
        } else {
            Clip { rect, ..clip }
        });
    }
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
    /// Where left, right, up and down go from each control that can be pressed.
    pub(super) ways: Vec<(u64, [Option<u64>; 4])>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct RunKey {
    text: String,
    /// Where each part ends, and its face or the picture's size.
    parts: Vec<(usize, Voiced)>,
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

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Voiced {
    Face(usize),
    Picture([u32; 2]),
}

/// One part of a text that is to be set.
#[derive(Clone, Copy)]
enum Piece<'a> {
    Say { text: &'a str, heading: bool },
    Picture([u32; 2]),
}

pub(super) struct Set {
    parts: Vec<Voiced>,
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
    fn compose(
        &mut self,
        pieces: &[Piece<'_>],
        voice: Voice,
        width: f64,
        align: Align,
        tabular: bool,
    ) -> Set {
        let pixels = voice.pixels;
        let mut text = String::new();
        let parts: Vec<_> = pieces
            .iter()
            .map(|piece| match *piece {
                Piece::Say {
                    text: said,
                    heading,
                } => {
                    text.push_str(said);
                    let face = self.face(said, heading || voice.heading);
                    (text.len(), Voiced::Face(face))
                }
                Piece::Picture(size) => (text.len(), Voiced::Picture(size)),
            })
            .collect();
        let key = RunKey {
            text,
            parts,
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
        let parts: Vec<_> = key.parts.iter().map(|(_, part)| *part).collect();
        let atlas = &self.atlas;
        let entry = self.runs.entry(key).or_insert_with(|| {
            let spans: Vec<_> = pieces
                .iter()
                .zip(&parts)
                .map(|(piece, voiced)| match (*piece, *voiced) {
                    (Piece::Say { text, .. }, Voiced::Face(face)) => {
                        Span::Words(atlas.face(face), text)
                    }
                    (_, Voiced::Picture(size)) | (Piece::Picture(size), _) => Span::Picture(size),
                })
                .collect();
            (true, Arc::new(TextRun::of_spans(&spans, options)))
        });
        entry.0 = true;
        Set {
            parts,
            pixels,
            run: Arc::clone(&entry.1),
        }
    }

    pub(super) fn set(
        &mut self,
        text: &str,
        voice: Voice,
        width: f64,
        align: Align,
        tabular: bool,
    ) -> Set {
        let heading = voice.heading;
        self.compose(
            &[Piece::Say { text, heading }],
            voice,
            width,
            align,
            tabular,
        )
    }

    /// Set text no wider than `width`, its lines of one length where they are centred: a last word
    /// alone on its line is what makes a title look unset. Nobody sees it at the end of a wall of
    /// text, which is dear to set again and again.
    fn balanced(
        &mut self,
        pieces: &[Piece<'_>],
        voice: Voice,
        width: f64,
        align: Align,
        tabular: bool,
    ) -> Set {
        let set = self.compose(pieces, voice, width, Align::Left, tabular);
        let [mut widest, height] = set.size();
        let lines = height / f64::from(voice.pixels);
        if align == Align::Center && lines > 1.6 && lines < 16.0 {
            let mut narrowest = widest / 2.0;
            while widest - narrowest > f64::from(voice.pixels) / 4.0 {
                let middle = f64::midpoint(narrowest, widest).round();
                let tried = self.compose(pieces, voice, middle, Align::Left, tabular);
                let tried = tried.size();
                if tried[1] > height || tried[0] > middle {
                    narrowest = middle;
                } else {
                    widest = middle;
                }
            }
        }
        self.compose(pieces, voice, widest.ceil(), align, tabular)
    }

    /// The letters of a text that is all of one part.
    pub(super) fn marks(&mut self, set: &Set, tint: [f32; 4], shade: bool) -> Marks {
        self.part_marks(set, 0, tint, shade)
    }

    fn part_marks(&mut self, set: &Set, part: usize, tint: [f32; 4], shade: bool) -> Marks {
        let light = 0.2126 * tint[0] + 0.7152 * tint[1] + 0.0722 * tint[2] > 0.2;
        let Some(Voiced::Face(face)) = set.parts.get(part).copied() else {
            return Marks {
                glyphs: Arc::default(),
                tint,
                shade: None,
            };
        };
        let span = (&*set.run, u32::try_from(part).unwrap_or(u32::MAX));
        Marks {
            glyphs: self.atlas.marks(face, set.pixels, span, None),
            tint,
            // Dark letters are for a bright scene, which a dark shadow would only muddy.
            shade: (shade && light).then(|| {
                // Thin strokes need more under them than a banner's.
                let (depth, gain) = if face % 2 == HEADING {
                    (0.7, 3)
                } else {
                    (0.9, 6)
                };
                (
                    self.atlas.marks(face, set.pixels, span, Some(gain)),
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
    bands: Vec<Band>,
    /// Where what scrolls of it begins and ends, if it has to.
    scrolls: Option<[f64; 2]>,
    /// How tall it is whatever is in it, for a menu whose pages change under one title.
    frame: Option<f64>,
}

impl Block {
    fn push(&mut self, key: Identity, rect: [f64; 4], draw: Draw) {
        self.items.push(Item::new(key, rect, draw));
    }

    /// Draw it so many times as large about its middle, and so clear. It keeps its room.
    fn drawn(&mut self, grown: f64, alpha: f32) {
        let middle = self.size.map(|side| side / 2.0);
        for item in &mut self.items {
            let shown = &mut item.shown;
            shown.alpha *= alpha;
            shown.grown *= grown;
            for (axis, middle) in middle.into_iter().enumerate() {
                let about = middle * (1.0 - grown);
                shown.shift[axis] = shown.shift[axis].mul_add(grown, about);
                if let Some(clip) = &mut shown.clip {
                    clip.rect[axis] = clip.rect[axis].mul_add(grown, about);
                    clip.rect[axis + 2] *= grown;
                }
            }
            if let Some(clip) = &mut shown.clip {
                clip.radius *= grown;
                clip.fade *= grown;
            }
        }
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
        let items = other.items.into_iter();
        self.items.extend(items.map(|item| item.shifted([x, y])));
        self.lines.extend(other.lines.into_iter().map(|line| Line {
            rect: shift(line.rect),
            ..line
        }));
        let grips = other.grips.into_iter();
        self.grips.extend(grips.map(|grip| grip.shifted([x, y])));
        self.bands.extend(other.bands.into_iter().map(|mut band| {
            band.view = shift(band.view);
            band
        }));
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
    Text(usize, &'a Words, Look),
    Bar(usize, &'a Bar),
    Prompts(Vec<(usize, &'a Prompt)>),
    Control(&'a Control, Held),
    Picture(usize, &'a Picture),
    /// A box, and what stands in it.
    Nest(usize, &'a Nest, Vec<Row<'a>>),
    /// The room that is left over.
    Space,
    Mark(usize, &'a crate::frame::ui::Mark),
}

/// What is drawn behind something: a colour, or a picture in that colour.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Backing {
    tint: [f32; 4],
    skin: Option<Skin>,
}

/// Rows that share a panel, or stand together on the scene.
struct Section<'a> {
    panel: Option<Backing>,
    rows: Vec<Row<'a>>,
    /// The first row that stays in sight at the bottom.
    foot: Option<usize>,
}

/// Everything a layout reads.
#[derive(Clone, Copy)]
pub(super) struct Scene<'a> {
    pub(super) canvas: Canvas,
    pub(super) theme: &'a Theme,
    pub(super) groups: &'a [&'a Group],
    pub(super) touch: Option<&'a TouchOverlay>,
    pub(super) art: &'a Art,
    /// How each control is held, in the order described.
    pub(super) held: &'a [Held],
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

/// How a control is held, and how far its look has come to showing it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Held {
    pub(super) state: State,
    /// From none to one: how much it shows the focus, and how far it is pressed in.
    pub(super) lit: f32,
    pub(super) sunk: f32,
}

impl Held {
    pub(super) const fn of(state: State) -> Self {
        Self {
            state,
            lit: match state {
                State::Idle => 0.0,
                State::Focused | State::Pressed => 1.0,
            },
            sunk: match state {
                State::Pressed => 1.0,
                State::Idle | State::Focused => 0.0,
            },
        }
    }
}

/// One group's column being set: its unit after any reduction, and its place among the groups.
#[derive(Clone, Copy)]
struct Column<'a> {
    theme: &'a Theme,
    art: &'a Art,
    scrolled: &'a HashMap<BandKey, f64>,
    unit: f64,
    group: usize,
    place: Place,
    /// Whether its texts are over the scene, and so need a shadow.
    bare: bool,
    /// The buttons of a pad that turn its pages, while its player holds one.
    turns: Option<&'a [Prompt; 2]>,
    /// How tall a menu with pages can be. All its pages are then of one size.
    framed: Option<f64>,
    /// How things narrower than their box stand in it.
    align: Align,
    /// How the texts of its part of the screen stand, for a box in it that says nothing else.
    texts: Align,
    /// How wide the controls of a page are, for one under another to end where it does.
    buttons: f64,
    /// Whether this is inside a box, where controls are only as wide as they have to be.
    nested: bool,
    /// How tall a tile or a panel in it is at least, to be as tall as those beside it.
    stretch: f64,
    /// What texts are drawn in that name no colour, where that is not the theme's ink.
    ink: Option<[f32; 4]>,
    /// A number for its title and its open page, which its lists that scroll are known by.
    head: u64,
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
        self.align == Align::Center
    }

    /// How far from the left something this wide stands in more room.
    fn aside(&self, spare: f64) -> f64 {
        match self.align {
            Align::Left => 0.0,
            Align::Center => (spare / 2.0).round(),
            Align::Right => spare,
        }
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
    fn text(&self, kind: &mut Type, words: &Words, look: &Look, width: f64) -> Set {
        let mut voice = self.voice(look.size);
        if look.size.display() {
            let pieces = self.pieces(words, voice);
            let natural = kind.compose(&pieces, voice, 1e6, Align::Left, look.tabular);
            let natural = natural.size()[0];
            if natural > width {
                let fitted = (f64::from(voice.pixels) * width / natural).floor() as u32;
                voice.pixels = fitted.max(self.voice(Size::Title).pixels);
            }
        }
        let pieces = self.pieces(words, voice);
        kind.balanced(&pieces, voice, width, look.align, look.tabular)
    }

    /// The parts of a text at the size it is set in. A picture is a little taller than a capital.
    fn pieces<'w>(&self, words: &'w Words, voice: Voice) -> Vec<Piece<'w>> {
        let piece = |(part, text): (crate::frame::ui::Part, &'w str)| match part.picture {
            None => Piece::Say {
                text,
                heading: part.strong,
            },
            Some(picture) => {
                let high = (f64::from(voice.pixels) * 1.15).round();
                let [across, down] = self.art.size(picture).unwrap_or([1.0; 2]);
                let wide = (high * f64::from(across / down)).round().max(1.0);
                Piece::Picture([wide, high].map(|side| side as u32))
            }
        };
        words.each().map(piece).collect()
    }

    /// Draw a text's parts, each in its own colour where it has one.
    fn write(
        &self,
        kind: &mut Type,
        block: &mut Block,
        (element, words): (usize, &Words),
        (set, rect): (&Set, [f64; 4]),
        (tint, shade): ([f32; 4], bool),
    ) {
        for (at, (part, _)) in words.each().enumerate() {
            let key = Identity::Element(self.group, element, at);
            if let Some(asset) = part.picture {
                let span = u32::try_from(at).unwrap_or(u32::MAX);
                let place = set.run.glyphs().iter().find(|glyph| glyph.span == span);
                let (Some(place), Some(Voiced::Picture([wide, high]))) = (place, set.parts.get(at))
                else {
                    continue;
                };
                let [x, y] = place.pen.map(|side| side as f64);
                let [r, g, b, a] = part.color.map_or([1.0; 4], linear);
                block.push(
                    key,
                    [rect[0] + x, rect[1] + y, f64::from(*wide), f64::from(*high)],
                    Draw::Picture {
                        asset,
                        tint: [r, g, b, a * tint[3]],
                        turned: 0.0,
                    },
                );
                continue;
            }
            let tint = part.color.map_or(tint, |color| {
                let [r, g, b, a] = linear(color);
                [r, g, b, a * tint[3]]
            });
            let marks = kind.part_marks(set, at, tint, shade);
            block.push(key, rect, Draw::Marks(marks));
        }
        let key = Identity::Element(self.group, element, 0);
        block.say(key, &words.text, self.place, set.pixels, rect);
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
                        ..Plate::default()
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

    fn control(&self, kind: &mut Type, control: &Control, held: Held, width: f64) -> Block {
        match &control.works {
            Works::Press | Works::Tile => {}
            Works::Tabs(names, open) => {
                return self.tabs(kind, control, (names, *open), held, width);
            }
            Works::Slot(cell) => return self.slot(kind, (control, cell), held, width),
            _ => return self.value(kind, control, held, width),
        }
        let mut block = Block::default();
        let tinted = |[r, g, b, _]: [f32; 4], a: f32| [r, g, b, a];
        let tones = self.tones(control.enabled, held);
        let text = tones.text;
        let side = self.px(14.0);
        let card = control.detail.is_some();
        let icon = self.icon(control);
        let room = (width - 2.0 * side - icon.map_or(0.0, |[wide, _]| wide)).max(1.0);
        let align = if card { Align::Left } else { Align::Center };
        let label = [Piece::Say {
            text: &control.label,
            heading: true,
        }];
        let label = kind.balanced(&label, self.strong(16.0), room, align, true);
        let detail = control
            .detail
            .as_ref()
            .map(|detail| kind.set(detail, self.plain(15.0), room, Align::Left, true));
        let mut rows = vec![(label, control.label.as_str(), text)];
        if let (Some(set), Some(detail)) = (detail, &control.detail) {
            // Dark letters on the accent fade sooner than pale ones on a panel.
            let faint = 0.16_f32.mul_add(held.lit, 0.72);
            rows.push((set, detail, tinted(text, text[3] * faint)));
        }
        let gap = self.px(2.0);
        let tall =
            rows.iter().map(|row| row.0.size()[1]).sum::<f64>() + if card { gap } else { 0.0 };
        let around = 2.0 * self.px(if card { 11.0 } else { 8.0 });
        let high = icon.map_or(0.0, |[_, high]| high);
        let height = (tall.max(high) + around).max(self.px(44.0));
        let key = |part: u8| Identity::Control(control.id, part);
        self.plate(&mut block, control, (&tones, held), [width, height]);
        let mut y = ((height - tall) / 2.0).round();
        let mut start = side;
        if let Some([across, high]) = icon {
            let label = rows[0].0.size()[0];
            if !card {
                start = ((width - label - across) / 2.0).round();
            }
            let gap = self.px(if card { 12.0 } else { 9.0 });
            let at = [start, ((height - high) / 2.0).round(), across - gap, high];
            if let Some(asset) = control.icon {
                let tint = [1.0, 1.0, 1.0, if control.enabled { 1.0 } else { 0.4 }];
                block.push(key(4), at, self.fitted(asset, tint, 0.0));
            }
            start += across;
        }
        for (part, (set, value, tint)) in rows.into_iter().enumerate() {
            let [wide, high] = set.size();
            let x = if card || icon.is_some() {
                start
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
        self.press_in(&mut block, held);
        block
    }

    /// Have it give way a little under a finger.
    fn press_in(&self, block: &mut Block, held: Held) {
        if held.sunk > 0.0 {
            // As many points on a wide button as on a small one.
            let by = 3.0 * self.unit / block.size[0].max(self.px(44.0));
            // It is still pressed where it stood, so that a finger on its edge does not slide off it.
            let button = |item: &mut Item| matches!(item.draw, Draw::Button { .. });
            let buttons: Vec<_> = block.items.extract_if(.., button).collect();
            block.drawn(by.mul_add(-f64::from(held.sunk), 1.0), 1.0);
            block.items.extend(buttons);
        }
    }

    /// Space between two rows, more where one kind of thing ends and another begins.
    fn gap(&self, before: &Row<'_>, after: &Row<'_>) -> f64 {
        let page = self.place == Place::Page && !self.nested;
        self.px(match (before, after) {
            (Row::Control(..), Row::Control(..)) => 8.0,
            (_, Row::Control(..)) | (Row::Control(..), _) if page => 30.0,
            // A small line is the heading of what follows it.
            (Row::Text(_, _, look), Row::Control(..)) if look.size == Size::Small => 6.0,
            (_, Row::Control(..)) | (Row::Control(..), _) => 16.0,
            (Row::Text(_, _, look), Row::Text(..)) if look.size.display() => 6.0,
            (Row::Text(_, _, look), Row::Text(..)) if look.size == Size::Title => 6.0,
            (Row::Text(..), Row::Text(..)) => 3.0,
            // A name over a head is one thing with the bar under it.
            _ if self.place == Place::Over => 4.0,
            _ => 9.0,
        })
    }

    fn row(&self, kind: &mut Type, row: &Row<'_>, width: f64) -> Block {
        let mut block = Block::default();
        match row {
            Row::Text(element, words, look) => {
                let set = self.text(kind, words, look, width);
                let [wide, tall] = set.size();
                let x = match look.align {
                    Align::Left => 0.0,
                    Align::Center => ((width - wide) / 2.0).round(),
                    Align::Right => width - wide,
                };
                let rect = [x, 0.0, wide, tall];
                if look.paints(&words.text) {
                    // Inside a box only the box says what is behind it.
                    let shade = self.bare || look.panel.is_none() && !self.nested;
                    let tint = match self.ink {
                        Some([r, g, b, a]) if look.plain => [r, g, b, a * look.alpha],
                        _ => look.tint(),
                    };
                    let drawn = (tint, shade);
                    self.write(kind, &mut block, (*element, words), (&set, rect), drawn);
                }
                block.size = [width, tall];
            }
            Row::Bar(element, bar) => {
                let points = if self.place == Place::Over { 6.0 } else { 9.0 };
                let height = bar.size[1].map_or(points, f64::from);
                let height = self.px(height).max(3.0);
                let whole = width;
                let width = bar.size[0].map_or(width, |wide| self.px(f64::from(wide)).min(width));
                let x = self.aside(whole - width);
                let color = bar.color.unwrap_or(self.theme.accent);
                let fraction = &bar.fraction;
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
                    [x, 0.0, width, height],
                    Draw::Plate(bar(track), None),
                );
                if *fraction > 0.0 {
                    // Even a last sliver of health is a whole dot.
                    let wide = (width * f64::from(*fraction)).round().max(height);
                    let fill = linear(color);
                    block.push(key(1), [x, 0.0, wide, height], Draw::Plate(bar(fill), None));
                }
                block.size = [whole, height];
            }
            Row::Prompts(prompts) => {
                let set = self.prompts(kind, prompts, width);
                let [wide, tall] = set.size;
                block.absorb(set, [self.aside(width - wide), 0.0]);
                block.size = [width, tall];
            }
            Row::Control(control, held) => {
                let page = self.place == Place::Page && !self.nested;
                let wide = if page { self.buttons.min(width) } else { width };
                let set = self.control(kind, control, *held, wide);
                let [across, tall] = set.size;
                block.absorb(set, [self.aside(width - across), 0.0]);
                block.size = [width, tall];
            }
            Row::Picture(element, picture) => {
                let [wide, tall] = self.picture_size(picture, width);
                let rect = [self.aside(width - wide), 0.0, wide, tall];
                let [r, g, b, a] = linear(picture.tint);
                let tint = [r, g, b, a * picture.alpha];
                let key = Identity::Element(self.group, *element, 0);
                block.push(key, rect, self.fitted(picture.asset, tint, picture.turned));
                block.size = [width, tall];
            }
            Row::Nest(element, nest, rows) => {
                let set = self.nest(kind, (*element, nest), rows, width);
                let [wide, tall] = set.size;
                block.absorb(set, [self.aside(width - wide), 0.0]);
                block.size = [width, tall];
            }
            Row::Space | Row::Mark(..) => block.size = [width, 0.0],
        }
        block
    }

    /// The width a row asks for, given the most it may have.
    fn natural(&self, kind: &mut Type, row: &Row<'_>, most: f64) -> f64 {
        match row {
            Row::Text(_, words, look) => {
                // A display line may be as wide as the picture, other text keeps to the measure.
                let limit = if look.size.display() {
                    most
                } else {
                    most.min(self.px(MEASURE))
                };
                self.text(kind, words, look, limit).size()[0]
            }
            Row::Bar(_, bar) => self.px(match bar.size[0] {
                Some(points) => f64::from(points),
                // Over a head it is as long as a short name.
                None if self.place == Place::Over => 64.0,
                None => BAR,
            }),
            Row::Picture(_, picture) => self.picture_size(picture, most)[0],
            Row::Nest(_, nest, rows) => self.nest_natural(kind, nest, rows, most),
            Row::Space | Row::Mark(..) => 0.0,
            Row::Control(control, _) if matches!(control.works, Works::Slot(_)) => {
                self.slot_side(control)
            }
            Row::Prompts(prompts) => self.prompts(kind, prompts, most).size[0],
            Row::Control(control, _) if !control.works.pressed() => {
                self.value_natural(kind, control)
            }
            Row::Control(..) if self.place == Place::Page && !self.nested => self.px(PAGE_BUTTON),
            Row::Control(control, _) => {
                let label = kind.set(&control.label, self.strong(16.0), 1e6, Align::Left, true);
                let detail = control.detail.as_ref().map_or(0.0, |detail| {
                    kind.set(detail, self.plain(15.0), 1e6, Align::Left, true)
                        .size()[0]
                });
                // A menu's buttons are as wide as a menu; one among a status display is not.
                let icon = self.icon(control).map_or(0.0, |[wide, _]| wide);
                let least = self.px(match self.place {
                    _ if self.nested => 44.0,
                    Place::Modal => 292.0,
                    Place::Center => 232.0,
                    _ => 112.0,
                });
                (label.size()[0].max(detail) + icon + 2.0 * self.px(14.0))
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
        let controls = section.rows.iter();
        let controls = controls.filter(|row| matches!(row, Row::Control(..)));
        let widest = controls.map(|row| self.natural(kind, row, most));
        let own = Self {
            buttons: widest.fold(0.0, f64::max).ceil(),
            ..*self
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
            let block = own.row(kind, row, width);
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
        if let Some(mut panel) = section.panel
            && panel.tint[3] > 0.0
        {
            if modal {
                // Whoever reads a menu has stopped looking at the scene.
                panel.tint[3] = 1.0 - 0.1 * (1.0 - panel.tint[3]);
            }
            let draw = self.backing(panel, size, modal);
            let key = Identity::Panel(self.group, index);
            whole.push(key, [0.0, 0.0, size[0], size[1]], draw);
        }
        whole.absorb(inside, padding);
        whole.frame = whole.frame.map(|tall| tall + padding[1]);
        whole.size = size;
        whole
    }

    /// What draws a panel of this size: the picture it names, once that is here, or a plate.
    fn backing(&self, panel: Backing, size: [f64; 2], modal: bool) -> Draw {
        let Backing { tint, skin } = panel;
        if let Some(draw) = skin.and_then(|skin| self.skinned(skin, tint)) {
            return draw;
        }
        // Its picture is on its way. The theme's plain panel is there meanwhile.
        let own = linear(self.theme.panel);
        let fill = if skin.is_some() && tint[..3] == [1.0; 3] {
            [own[0], own[1], own[2], own[3] * tint[3]]
        } else {
            tint
        };
        let edge = linear(self.theme.border);
        // A panel that fades takes its border and shadow with it.
        let strength = (fill[3] / own[3].max(0.01)).min(1.0);
        let corner = self.corner() * if modal { 1.6 } else { 1.0 };
        Draw::Plate(
            Plate {
                radius: corner.min(size[1] as f32 / 2.0),
                fill,
                border: self.border(),
                edge: [edge[0], edge[1], edge[2], edge[3] * strength],
                ..Plate::default()
            },
            Some(self.shadow(if modal { 36.0 } else { 14.0 }, 0.34 * strength)),
        )
    }

    /// A picture round a box, if it is here.
    fn skinned(&self, skin: Skin, tint: [f32; 4]) -> Option<Draw> {
        self.art.size(skin.picture)?;
        Some(Draw::Frame {
            asset: skin.picture,
            tint,
            edge: [skin.edge, (f64::from(skin.wide) * self.unit).round() as f32],
        })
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
fn held<'a>(scene: &Scene<'a>, index: usize) -> &'a [Held] {
    let before = scene.groups[..index].iter();
    let before: usize = before.map(|group| controls(group)).sum();
    &scene.held[before.min(scene.held.len())..]
}

pub(super) fn controls(group: &Group) -> usize {
    let elements = group.elements.iter();
    elements
        .filter(|element| matches!(element, Element::Control(_)))
        .count()
}

/// The rows of a box, up to its close or the end of its group. `elements` goes on after it.
fn inside<'a>(
    elements: &mut dyn Iterator<Item = (usize, &'a Element)>,
    setting: Setting<'_>,
    held: &mut dyn Iterator<Item = Held>,
) -> Vec<Row<'a>> {
    let mut rows: Vec<Row<'a>> = Vec::new();
    while let Some((index, element)) = elements.next() {
        let row = match element {
            Element::Close => break,
            element => row_of((index, element), elements, setting, held),
        };
        match (rows.last_mut(), row) {
            (Some(Row::Prompts(before)), Row::Prompts(more)) => before.extend(more),
            (_, row) if row.holds() => rows.push(row),
            _ => {}
        }
    }
    rows
}

impl Row<'_> {
    /// Whether it is there at all: a box with nothing in it keeps no room.
    fn holds(&self) -> bool {
        match self {
            Self::Nest(_, nest, rows) => {
                !rows.is_empty() || nest.size[1].is_some() || matches!(nest.kind, Kind::Map(_))
            }
            _ => true,
        }
    }
}

/// One element as a row, with what is in it if it is a box.
fn row_of<'a>(
    (index, element): (usize, &'a Element),
    rest: &mut dyn Iterator<Item = (usize, &'a Element)>,
    setting: Setting<'_>,
    held: &mut dyn Iterator<Item = Held>,
) -> Row<'a> {
    match element {
        Element::Text(words, rank, style) => {
            Row::Text(index, words, Look::of(style.as_ref(), *rank, setting))
        }
        Element::Bar(bar) => Row::Bar(index, bar),
        Element::Prompt(prompt) => Row::Prompts(vec![(index, prompt)]),
        Element::Control(control) => {
            Row::Control(control, held.next().unwrap_or(Held::of(State::Idle)))
        }
        Element::Image(picture) => Row::Picture(index, picture),
        Element::Open(nest) => {
            // Texts stand in a box as the box says, unless they say so themselves.
            let setting = Setting {
                align: nest.align.unwrap_or(setting.align),
                ..setting
            };
            Row::Nest(index, nest, inside(rest, setting, held))
        }
        Element::Mark(mark) => Row::Mark(index, mark),
        Element::Space | Element::Close => Row::Space,
    }
}

/// Split a group into runs of rows on the same panel.
fn sections<'a>(group: &'a Group, theme: &Theme, held: &[Held]) -> Vec<Section<'a>> {
    let mut held = held.iter().copied();
    let setting = group.setting(theme);
    let (tint, skin) = theme.ground();
    let shared = (!setting.bare).then_some(Backing { tint, skin });
    let mut sections: Vec<Section<'a>> = Vec::new();
    let mut elements = group.elements.iter().enumerate();
    while let Some((index, element)) = elements.next() {
        let row = row_of((index, element), &mut elements, setting, &mut held);
        if !row.holds() {
            continue;
        }
        let panel = match &row {
            // A modal is one panel, whatever its texts say.
            _ if group.place == Place::Modal => shared,
            Row::Text(_, _, look) => look.panel_tint().map(|tint| Backing {
                tint,
                skin: look.skin,
            }),
            // A box that says what is behind it has it for itself.
            Row::Nest(_, nest, _) if nest.panel.is_some() => None,
            _ => shared,
        };
        match sections.last_mut() {
            Some(last) if last.panel == panel => match (last.rows.last_mut(), row) {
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
        Element::Text(words, rank, style) => {
            Look::of(style.as_ref(), *rank, setting).paints(&words.text)
        }
        Element::Open(nest) => nest.size[1].is_some() || matches!(nest.kind, Kind::Map(_)),
        Element::Close | Element::Space => false,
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
        .copied()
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
    column.scroll(&scroll::Hold {
        key,
        tall,
        at,
        unit,
        ink: linear(scene.theme.ink),
        frame: scroll::Frame::Group,
    })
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
        let setting = group.setting(scene.theme);
        let column = Column {
            theme: scene.theme,
            art: scene.art,
            scrolled: scene.scrolled,
            unit,
            group: index,
            place: group.place,
            bare: setting.bare,
            turns: group.turns.as_ref(),
            framed: has_pages(group).then(|| tall.min((FRAME[1] * unit).round())),
            align: match across(group.place) {
                _ if group.place == Place::Free => setting.align,
                Across::Left => Align::Left,
                Across::Centre => Align::Center,
                Across::Right => Align::Right,
            },
            texts: setting.align,
            buttons: 0.0,
            nested: false,
            stretch: 0.0,
            ink: None,
            head: scroll::key(group.place, &[(index, group)]).1,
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
            shown: Shown::default(),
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
    }
    free(kind, scene, &mut placed);
    placed.settle_ways(canvas.extent);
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
        let bands = block.bands.into_iter();
        self.bands.extend(bands.map(|band| Band { over, ..band }));
    }

    /// Work out where each control's four ways go, of those a player can choose now. What is off the
    /// picture and in nothing that scrolls cannot be seen, so it is not among them.
    fn settle_ways(&mut self, [width, height]: [f64; 2]) {
        for items in [&mut self.items, &mut self.over] {
            let mut stands = Vec::new();
            items.retain(|item| {
                // What has faded away is not there to be pressed either.
                if item.shown.alpha <= 0.0 {
                    return false;
                }
                let (Identity::Control(id, 0), Draw::Button { enabled, within }) =
                    (item.key, &item.draw)
                else {
                    return true;
                };
                let [x, y, wide, high] = item.seen();
                let middle = [x + wide / 2.0, y + high / 2.0];
                let seen = (0.0..=width).contains(&middle[0])
                    && (0.0..=height).contains(&middle[1])
                    || within.is_some();
                if seen && *enabled {
                    stands.push((id, item.seen()));
                }
                seen
            });
            ways::unscroll(&mut stands, &self.bands);
            self.ways.extend(ways::between(&stands));
        }
    }
}

/// Where a point of its own, as shares of the room, has something of this size.
fn at_share([across, down]: [f32; 2], room: [f64; 4], [wide, tall]: [f64; 2]) -> [f64; 2] {
    let [left, top, right, bottom] = room;
    [
        (right - left - wide)
            .mul_add(f64::from(across), left)
            .round(),
        (bottom - top - tall).mul_add(f64::from(down), top).round(),
    ]
}

/// The groups at places of the game's own choosing. They move nothing and nothing moves them.
fn free(kind: &mut Type, scene: &Scene<'_>, placed: &mut Placed) {
    let room = scene.canvas.safe();
    let [left, top, right, bottom] = room;
    let most = [(right - left).max(1.0), (bottom - top).max(1.0)];
    for (index, group) in scene.groups.iter().enumerate() {
        if group.place != Place::Free || !seen(group, scene.theme) {
            continue;
        }
        let mut block = Block::default();
        for reduced in REDUCED {
            let unit = scene.canvas.unit * reduced;
            block = column(kind, scene, &[(index, group)], unit, most);
            if block.size[0] <= most[0] && block.size[1] <= most[1] {
                break;
            }
        }
        let at = at_share(group.at, room, block.size);
        let mut set = Block::default();
        set.absorb(block, at);
        placed.take(set, group.over_play);
    }
}

/// One group that stands over a thing in the world, from its own top left.
pub(super) fn label(kind: &mut Type, scene: &Scene<'_>, index: usize) -> (Vec<Item>, [f64; 2]) {
    let [left, _, right, bottom] = scene.canvas.safe();
    let unit = scene.canvas.unit;
    let room = [(right - left).max(1.0), bottom.max(1.0)];
    let block = column(kind, scene, &[(index, scene.groups[index])], unit, room);
    (block.items, block.size)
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
        let free = |x: f64, y: f64| {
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
        // What stands in the middle makes room for a thumb's buttons by a step aside, where that is
        // enough: a hotbar over the hero is worse than one a little off the middle.
        let aside = buttons
            .iter()
            .flat_map(|[from, _, width, _]| [from - between - wide, from + width + between])
            .filter(|_| at % 3 == 1 && !free(x, own))
            .map(f64::round)
            .filter(|to| *to >= left && to + wide <= right && (to - x).abs() <= room[0] / 8.0)
            .filter(|to| free(*to, own))
            .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()));
        let x = aside.unwrap_or(x);
        let past = taken
            .iter()
            .flat_map(|[_, y, _, height]| {
                [(y - between - tall).floor(), (y + height + between).ceil()]
            })
            .filter(|y| *y >= top && y + tall <= bottom);
        let y = std::iter::once(own)
            .chain(past)
            .filter(|y| free(x, *y))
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
        placed.items.push(Item::new(
            key,
            [x - radius, y - radius, 2.0 * radius, 2.0 * radius].map(f64::round),
            Draw::Plate(
                Plate {
                    radius: length(radius),
                    fill,
                    border: length(border * point),
                    edge,
                    ..Plate::default()
                },
                None,
            ),
        ));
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
        placed.items.push(Item::new(
            Identity::TouchButton(index, 1),
            [
                (x - wide / 2.0).round(),
                (y - tall / 2.0).round(),
                wide,
                tall,
            ],
            Draw::Marks(kind.marks(&set, ink, false)),
        ));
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
