//! An outline font read as it was authored, measured and drawn at any whole pixel size.

use std::{borrow::Cow, cell::RefCell, collections::HashMap, fmt};

use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, HintingInstance, OutlinePen, SmoothMode, Target},
    raw::{
        TableProvider,
        tables::gpos::{Gpos, PairPos, PositionLookup},
    },
};
use zeno::{Command, Mask, Vector};

/// Larger glyphs have enough pixels to keep their authored shape.
const HINTED: u32 = 40;
/// The frame of a character the face lacks, drawn as an empty box.
const MISSING: u32 = DRAWN - 1;
/// Frames from here name an arrow drawn for a face that has none, by its scalar.
const DRAWN: u32 = 1 << 24;

/// Bytes that are not a font this face can draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceError;

impl fmt::Display for FaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "the font is not a TrueType or OpenType file with outlines for Latin letters; from a \
             collection (.ttc), save the one font out",
        )
    }
}

impl std::error::Error for FaceError {}

#[derive(Clone, Copy)]
pub(crate) struct Entry {
    pub(crate) frame: u32,
    /// Advance in ems.
    pub(crate) advance: f32,
    /// Ink box in ems from the pen, left, top, right and bottom with Y down.
    pub(crate) bounds: [f32; 4],
    pub(crate) missing: bool,
}

/// One outline font, optionally drawn heavier than it was authored.
pub struct Face {
    bytes: Cow<'static, [u8]>,
    /// How far every edge moves outward, in ems.
    weight: f32,
    units: f32,
    ascent: f32,
    descent: f32,
    widest_digit: f32,
    entries: RefCell<HashMap<char, Entry>>,
    kerns: RefCell<HashMap<(u32, u32), f32>>,
}

impl Face {
    /// Read a TrueType or OpenType font.
    ///
    /// # Errors
    /// Refuses bytes without the tables a face needs.
    pub fn new(bytes: impl Into<Cow<'static, [u8]>>) -> Result<Self, FaceError> {
        let bytes = bytes.into();
        let font = FontRef::new(&bytes).map_err(|_| FaceError)?;
        let line = font.metrics(Size::unscaled(), LocationRef::default());
        let units = f32::from(line.units_per_em);
        if units <= 0.0 || font.charmap().map('a').is_none() && font.charmap().map('A').is_none() {
            return Err(FaceError);
        }
        let (ascent, descent) = (line.ascent / units, -line.descent / units);
        let mut face = Self {
            weight: 0.0,
            units,
            ascent,
            descent,
            widest_digit: 0.0,
            entries: RefCell::default(),
            kerns: RefCell::default(),
            bytes,
        };
        face.widest_digit = face.digits();
        Ok(face)
    }

    /// The same face with every stroke `ems` wider on each side.
    #[must_use]
    pub fn heavier(mut self, ems: f32) -> Self {
        self.weight = ems;
        self.entries.borrow_mut().clear();
        self.widest_digit = self.digits();
        self
    }

    fn digits(&self) -> f32 {
        ('0'..='9')
            .map(|digit| self.entry(digit).advance)
            .fold(0.0, f32::max)
    }

    fn font(&self) -> FontRef<'_> {
        FontRef::new(&self.bytes).expect("checked when the face was read")
    }

    /// Whether the face, or an arrow drawn for it, shows this character.
    pub fn has(&self, character: char) -> bool {
        !self.entry(character).missing
    }

    pub(crate) const fn ascent(&self) -> f32 {
        self.ascent
    }

    pub(crate) const fn descent(&self) -> f32 {
        self.descent
    }

    pub(crate) const fn widest_digit(&self) -> f32 {
        self.widest_digit
    }

    pub(crate) fn entry(&self, character: char) -> Entry {
        *self
            .entries
            .borrow_mut()
            .entry(character)
            .or_insert_with(|| self.read(character))
    }

    fn read(&self, character: char) -> Entry {
        let font = self.font();
        let Some(glyph) = font.charmap().map(character).filter(|id| id.to_u32() != 0) else {
            return if arrow(character).is_some() {
                Entry {
                    frame: DRAWN + u32::from(character),
                    advance: 0.86,
                    bounds: [0.08, -0.7, 0.78, 0.0],
                    missing: false,
                }
            } else {
                Entry {
                    frame: MISSING,
                    advance: 0.6,
                    bounds: [0.0, -0.7, 0.55, 0.0],
                    missing: true,
                }
            };
        };
        let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        let ink = metrics
            .bounds(glyph)
            .filter(|ink| ink.x_max > ink.x_min && ink.y_max > ink.y_min);
        let grow = ink.map_or(0.0, |_| self.weight);
        Entry {
            frame: glyph.to_u32(),
            // A heavier letter keeps most of its own space, so words stay as tight as they were.
            advance: metrics.advance_width(glyph).unwrap_or(0.0) / self.units + 1.2 * grow,
            bounds: ink.map_or([0.0; 4], |ink| {
                [
                    ink.x_min / self.units - grow,
                    -ink.y_max / self.units - grow,
                    ink.x_max / self.units + grow,
                    -ink.y_min / self.units + grow,
                ]
            }),
            missing: false,
        }
    }

    /// Adjustment between two glyphs in ems, from the font's own pair tables.
    pub(crate) fn kerning(&self, first: u32, second: u32) -> f32 {
        if first.max(second) >= DRAWN {
            return 0.0;
        }
        *self
            .kerns
            .borrow_mut()
            .entry((first, second))
            .or_insert_with(|| {
                let font = self.font();
                let units = font
                    .gpos()
                    .ok()
                    .and_then(|gpos| pair(&gpos, GlyphId::new(first), GlyphId::new(second)))
                    .or_else(|| {
                        let kern = font.kern().ok()?;
                        kern.subtables()
                            .filter_map(Result::ok)
                            .filter(skrifa::raw::tables::kern::Subtable::is_horizontal)
                            .find_map(|table| match table.kind().ok()? {
                                skrifa::raw::tables::kern::SubtableKind::Format0(pairs) => {
                                    pairs.kerning(GlyphId::new(first), GlyphId::new(second))
                                }
                                _ => None,
                            })
                            .map(|value| f32::from(i16::try_from(value).unwrap_or(0)))
                    });
                units.unwrap_or(0.0) / self.units
            })
    }

    /// One frame's coverage at a pixel size: its bytes, its size, and its top left from the pen.
    pub(crate) fn raster(&self, frame: u32, pixels: u32) -> Option<(Vec<u8>, [u32; 2], [i32; 2])> {
        let path = self.outline(frame, pixels);
        if path.is_empty() {
            return None;
        }
        let (coverage, place) = Mask::new(path.as_slice()).render();
        (place.width > 0 && place.height > 0).then_some((
            coverage,
            [place.width, place.height],
            [place.left, place.top],
        ))
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "a glyph's pixel size is a small whole number"
    )]
    fn outline(&self, frame: u32, pixels: u32) -> Vec<Command> {
        let size = pixels as f32;
        if frame == MISSING {
            return hollow(size);
        }
        if frame >= DRAWN {
            return char::from_u32(frame - DRAWN)
                .and_then(arrow)
                .map_or_else(Vec::new, |turn| arrow_path(turn, size, self.weight));
        }
        let font = self.font();
        let glyphs = font.outline_glyphs();
        let Some(glyph) = glyphs.get(GlyphId::new(frame)) else {
            return Vec::new();
        };
        let mut pen = Pen(Vec::new());
        let raster = Size::new(size);
        let hint = (pixels <= HINTED)
            .then(|| {
                let target = Target::Smooth {
                    mode: SmoothMode::Light,
                    preserve_linear_metrics: true,
                    symmetric_rendering: true,
                };
                HintingInstance::new(&glyphs, raster, LocationRef::default(), target).ok()
            })
            .flatten();
        let drawn = hint
            .as_ref()
            .and_then(|hint| glyph.draw(DrawSettings::hinted(hint, false), &mut pen).ok());
        if drawn.is_none() {
            pen.0.clear();
            let plain = DrawSettings::unhinted(raster, LocationRef::default());
            if glyph.draw(plain, &mut pen).is_err() {
                return Vec::new();
            }
        }
        if self.weight > 0.0 {
            embolden(&mut pen.0, self.weight * size);
        }
        pen.0
    }
}

/// The first pair adjustment the `kern` feature's lookups name, in font units.
fn pair(gpos: &Gpos<'_>, first: GlyphId, second: GlyphId) -> Option<f32> {
    let features = gpos.feature_list().ok()?;
    let lookups = gpos.lookup_list().ok()?;
    let mut indices: Vec<u16> = features
        .feature_records()
        .iter()
        .filter(|record| record.feature_tag().to_be_bytes() == *b"kern")
        .filter_map(|record| record.feature(features.offset_data()).ok())
        .flat_map(|feature| {
            feature
                .lookup_list_indices()
                .iter()
                .map(skrifa::raw::types::BigEndian::get)
                .collect::<Vec<_>>()
        })
        .collect();
    indices.sort_unstable();
    indices.dedup();
    indices.into_iter().find_map(|index| {
        let Ok(PositionLookup::Pair(lookup)) = lookups.lookups().get(usize::from(index)) else {
            return extension(gpos, index, first, second);
        };
        lookup
            .subtables()
            .iter()
            .filter_map(Result::ok)
            .find_map(|table| adjustment(&table, first, second))
    })
}

fn extension(gpos: &Gpos<'_>, index: u16, first: GlyphId, second: GlyphId) -> Option<f32> {
    use skrifa::raw::tables::gpos::ExtensionSubtable;
    let lookups = gpos.lookup_list().ok()?;
    let PositionLookup::Extension(lookup) = lookups.lookups().get(usize::from(index)).ok()? else {
        return None;
    };
    lookup
        .subtables()
        .iter()
        .filter_map(Result::ok)
        .find_map(|table| match table {
            ExtensionSubtable::Pair(table) => adjustment(&table.extension().ok()?, first, second),
            _ => None,
        })
}

fn adjustment(table: &PairPos<'_>, first: GlyphId, second: GlyphId) -> Option<f32> {
    let value = match table {
        PairPos::Format1(table) => table
            .pair_sets()
            .get(usize::try_from(table.coverage().ok()?.get(first)?).ok()?)
            .ok()?
            .pair_value_records()
            .iter()
            .filter_map(Result::ok)
            .find(|record| GlyphId::from(record.second_glyph()) == second)?
            .value_record1()
            .x_advance(),
        PairPos::Format2(table) => {
            table.coverage().ok()?.get(first)?;
            let row = usize::try_from(table.class_def1().ok()?.get(first)).ok()?;
            let column = usize::try_from(table.class_def2().ok()?.get(second)).ok()?;
            table
                .class1_records()
                .get(row)
                .ok()?
                .class2_records()
                .get(column)
                .ok()?
                .value_record1()
                .x_advance()
        }
        // The two for fonts of more than 65,535 glyphs.
        PairPos::Format3(_) | PairPos::Format4(_) => None,
    };
    value.map(f32::from)
}

// Flip the y-up outline once, when constructing the y-down path.
struct Pen(Vec<Command>);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.push(Command::MoveTo([x, -y].into()));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.push(Command::LineTo([x, -y].into()));
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0
            .push(Command::QuadTo([cx, -cy].into(), [x, -y].into()));
    }

    fn curve_to(&mut self, cx: f32, cy: f32, dx: f32, dy: f32, x: f32, y: f32) {
        self.0.push(Command::CurveTo(
            [cx, -cy].into(),
            [dx, -dy].into(),
            [x, -y].into(),
        ));
    }

    fn close(&mut self) {
        self.0.push(Command::Close);
    }
}

fn points(command: &mut Command) -> Vec<&mut Vector> {
    match command {
        Command::MoveTo(a) | Command::LineTo(a) => vec![a],
        Command::QuadTo(a, b) => vec![a, b],
        Command::CurveTo(a, b, c) => vec![a, b, c],
        Command::Close => Vec::new(),
    }
}

/// Move every edge outward, controls with their curves. Contours that run the other way are
/// holes, which the same rule closes in.
fn embolden(path: &mut [Command], strength: f32) {
    let contours: Vec<Vec<Vector>> = path
        .chunk_by(|_, next| !matches!(next, Command::MoveTo(_)))
        .map(|contour| {
            contour
                .iter()
                .copied()
                .flat_map(|mut command| {
                    points(&mut command)
                        .into_iter()
                        .map(|point| *point)
                        .collect::<Vec<_>>()
                })
                .collect()
        })
        .collect();
    let area: f32 = contours
        .iter()
        .map(|contour| {
            (0..contour.len())
                .map(|index| {
                    let (a, b) = (contour[index], contour[(index + 1) % contour.len()]);
                    a.x * b.y - b.x * a.y
                })
                .sum::<f32>()
        })
        .sum();
    let side = strength * if area < 0.0 { -1.0 } else { 1.0 };
    let mut moved = contours.iter().flat_map(|contour| {
        let count = contour.len();
        // The nearest point each way that is not the same place, since a contour may end where
        // it began.
        let step = move |at: usize, by: usize| {
            (1..count)
                .map(|hop| contour[(at + hop * by) % count])
                .map(|other| [other.x - contour[at].x, other.y - contour[at].y])
                .map(|[x, y]| (x, y, x.hypot(y)))
                .find(|&(_, _, length)| length > 1e-4)
                .map_or([0.0; 2], |(x, y, length)| [x / length, y / length])
        };
        (0..count).map(move |index| {
            let ahead = step(index, 1);
            let behind = step(index, count - 1).map(|value| -value);
            let normal = [ahead[1] + behind[1], -ahead[0] - behind[0]];
            let share = 1.0 + ahead[0] * behind[0] + ahead[1] * behind[1];
            // A square corner stays square. A sharper one would run out into a spike.
            let long = normal[0].hypot(normal[1]);
            let reach = side / share.max(long / 1.45).max(1e-3);
            Vector::new(
                contour[index].x + reach * normal[0],
                contour[index].y + reach * normal[1],
            )
        })
    });
    for command in path.iter_mut() {
        for point in points(command) {
            *point = moved.next().expect("one place for each point");
        }
    }
}

fn polygon(path: &mut Vec<Command>, points: impl IntoIterator<Item = [f32; 2]>) {
    for (index, point) in points.into_iter().enumerate() {
        path.push(if index == 0 {
            Command::MoveTo(point.into())
        } else {
            Command::LineTo(point.into())
        });
    }
    path.push(Command::Close);
}

fn hollow(size: f32) -> Vec<Command> {
    let [width, height] = [0.5, 0.7].map(|share: f32| (size * share).round().max(3.0));
    let line = (size / 16.0).round().max(1.0);
    let mut path = Vec::new();
    polygon(
        &mut path,
        [[0.0, -height], [width, -height], [width, 0.0], [0.0, 0.0]],
    );
    polygon(
        &mut path,
        [
            [line, line - height],
            [line, -line],
            [width - line, -line],
            [width - line, line - height],
        ],
    );
    path
}

/// The direction an arrow points, as a unit step.
fn arrow(character: char) -> Option<[f32; 2]> {
    match character {
        '←' => Some([-1.0, 0.0]),
        '→' => Some([1.0, 0.0]),
        '↑' => Some([0.0, -1.0]),
        '↓' => Some([0.0, 1.0]),
        _ => None,
    }
}

/// An arrow the height of a capital, centred on one.
fn arrow_path([x, y]: [f32; 2], size: f32, weight: f32) -> Vec<Command> {
    let half = 0.045 + weight;
    // Along the arrow and across it, from the tail round the head and back.
    let shape = [
        [-0.32, -half],
        [0.17, -half],
        [0.0, -0.17 - 1.4 * half],
        [0.0 + 2.4 * half, -0.17 - 1.4 * half],
        [0.35, 0.0],
        [0.0 + 2.4 * half, 0.17 + 1.4 * half],
        [0.0, 0.17 + 1.4 * half],
        [0.17, half],
        [-0.32, half],
    ];
    let mut path = Vec::new();
    polygon(
        &mut path,
        shape.map(|[along, across]| {
            [
                (0.43 + along * x - across * y) * size,
                (-0.355 + along * y + across * x) * size,
            ]
        }),
    );
    path
}
