//! Whole-pixel text layout over a cooked font's strikes or an outline face at one size.

use thrum_asset::layout::{FontGlyph, NO_OUTLINE};
use thrum_asset::{FontProduct, FontStrike};

use crate::{SpriteRow, face::Face};

/// Horizontal alignment within the text box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Alignment {
    /// Align to the left edge.
    #[default]
    Left,
    /// Place equal whole-pixel margins on either side, rounding down on the left.
    Centre,
    /// Align to the right edge.
    Right,
}

/// Treatment of the last line when text exceeds its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Elision {
    /// Keep the beginning followed by an ellipsis.
    #[default]
    End,
    /// Keep both ends around an ellipsis.
    Middle,
}

/// Text styling and fitting in output pixels.
#[derive(Clone, Copy, Debug)]
pub struct TextOptions {
    /// Requested authored size in points. For a pixel font, a whole multiple of its size.
    pub points: f32,
    /// Interface scale. An outline font must have an exact strike at this scale.
    pub scale: u32,
    /// Width and height of the text box in output pixels.
    pub extent: [u32; 2],
    /// Horizontal alignment.
    pub alignment: Alignment,
    /// Wrap at the last space that fits on a line.
    pub wrap: bool,
    /// How to shorten the last visible line.
    pub elision: Elision,
    /// Reserve the widest digit's advance for every ASCII digit.
    pub tabular_digits: bool,
    /// Draw outline frames beneath the fill frames.
    pub outlined: bool,
}

/// How a face sets a text, in output pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceText {
    /// Height of the em.
    pub pixels: u32,
    /// Longest line. Text wraps at the last space that fits, and inside a word only when the
    /// word alone is longer.
    pub width: u32,
    /// Horizontal alignment within `width`.
    pub alignment: Alignment,
    /// Reserve the widest digit's advance for every ASCII digit.
    pub tabular_digits: bool,
    /// Space added between lines, in ems.
    pub leading: f32,
    /// Space added after each letter, in ems. Large text reads better a little tighter.
    pub tracking: f32,
}

/// A part of a text set in several faces.
#[derive(Clone, Copy)]
pub enum Span<'a> {
    /// Words in this face.
    Words(&'a Face, &'a str),
    /// Room for a picture this wide and high in output pixels, which stands among the letters like
    /// one of them, its middle at theirs.
    Picture([u32; 2]),
}

/// The frame of a glyph that is only room for a picture.
const PICTURE: u32 = NO_OUTLINE - 1;

/// A request that does not name a cooked text size.
#[derive(Clone, Copy, Debug)]
pub enum TextError {
    /// This scale has no sheet.
    Scale(u32),
    /// This point size was not cooked at the requested scale.
    Size {
        /// Size requested by the game.
        points: f32,
        /// Interface scale requested by the game.
        scale: u32,
    },
}

impl std::fmt::Display for TextError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Scale(scale) => write!(f, "font scale {scale} was not cooked"),
            Self::Size { points, scale } => {
                write!(f, "font size {points} was not cooked at scale {scale}")
            }
        }
    }
}

impl std::error::Error for TextError {}

/// A glyph's frame indices and pen position relative to the snapped box origin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RunGlyph {
    /// Fill frame in the run's sheet.
    pub frame: u32,
    /// Optional outline frame in the same sheet.
    pub outline: Option<u32>,
    /// Baseline pen position from the top left of the text box, in output pixels. For a picture it
    /// is the picture's own top left.
    pub pen: [i64; 2],
    /// Which of the text's spans it is from.
    pub span: u32,
}

/// Laid-out glyph offsets, rigid when the box moves.
#[derive(Debug)]
pub struct TextRun {
    glyphs: Vec<RunGlyph>,
    missing: usize,
    magnification: u32,
    sheet_scale: u32,
    size: [u32; 2],
    elided: bool,
}

impl TextRun {
    /// Lay out text against exactly one cooked font and sheet.
    ///
    /// # Errors
    /// Returns the missing size or scale when the request would require resampling the font.
    pub fn new(font: &FontProduct, text: &str, options: TextOptions) -> Result<Self, TextError> {
        Self::build(font, text, options, false)
    }

    pub(crate) fn for_tree(
        font: &FontProduct,
        text: &str,
        options: TextOptions,
    ) -> Result<Self, TextError> {
        Self::build(font, text, options, true)
    }

    fn build(
        font: &FontProduct,
        text: &str,
        options: TextOptions,
        stable_digits: bool,
    ) -> Result<Self, TextError> {
        let (strike, magnification) = select(font, options)?;
        Ok(Self::of_strikes(
            &[(Strike::Cooked(strike), text)],
            magnification,
            options,
            stable_digits,
        ))
    }

    fn of_strikes(
        spans: &[(Strike<'_>, &str)],
        magnification: u32,
        options: TextOptions,
        stable_digits: bool,
    ) -> Self {
        let mut layout = Layout {
            strikes: spans.iter().map(|(strike, _)| *strike).collect(),
            options,
            magnification,
            glyphs: Vec::new(),
            missing: 0,
            size: [0; 2],
            elided: false,
            digit_bounds: vec![None; spans.len()],
        };
        for (span, (strike, _)) in spans.iter().enumerate() {
            if stable_digits && options.tabular_digits && ('0'..='9').all(|ch| strike.has(ch)) {
                let bounds = ('0'..='9').map(|ch| layout.glyph(span, ch).0.bounds);
                layout.digit_bounds[span] = Some(bounds.fold([0; 4], |a, b| {
                    [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ]
                }));
            }
        }
        layout.shape(spans.iter().map(|(_, text)| *text));
        Self {
            glyphs: layout.glyphs,
            missing: layout.missing,
            magnification,
            sheet_scale: spans.first().map_or(1, |(strike, _)| strike.sheet_scale()),
            size: layout
                .size
                .map(|side| u32::try_from(side).unwrap_or(u32::MAX)),
            elided: layout.elided,
        }
    }

    /// Lay out text in an outline face. Every line is kept, so nothing is elided.
    pub fn of_face(face: &Face, text: &str, set: FaceText) -> Self {
        Self::of_spans(&[Span::Words(face, text)], set)
    }

    /// Lay out words of several faces, and pictures among them, as one text.
    pub fn of_spans(spans: &[Span<'_>], set: FaceText) -> Self {
        let strikes: Vec<_> = spans
            .iter()
            .map(|span| match *span {
                Span::Words(face, text) => (Strike::Face(face, set), text),
                Span::Picture(size) => (Strike::Picture(size, set), "\u{fffc}"),
            })
            .collect();
        let options = TextOptions {
            points: 0.0,
            scale: 1,
            extent: [set.width, u32::MAX],
            alignment: set.alignment,
            wrap: true,
            elision: Elision::End,
            tabular_digits: set.tabular_digits,
            outlined: false,
        };
        Self::of_strikes(&strikes, 1, options, true)
    }

    /// Pen positions and frame indices in reading order.
    pub fn glyphs(&self) -> &[RunGlyph] {
        &self.glyphs
    }

    /// Number of missing Unicode characters in the run before fitting it to the box.
    pub const fn missing(&self) -> usize {
        self.missing
    }

    /// Scale of the sheet the run was laid out against.
    pub const fn sheet_scale(&self) -> u32 {
        self.sheet_scale
    }

    /// Ink and advance extent of the fitted lines, including line metrics.
    pub const fn size(&self) -> [u32; 2] {
        self.size
    }

    /// Whether the requested text was shortened or could not be drawn in its box.
    pub const fn elided(&self) -> bool {
        self.elided
    }

    pub(crate) fn tabular_supported(font: &FontProduct, options: TextOptions) -> bool {
        select(font, options)
            .is_ok_and(|(strike, _)| ('0'..='9').all(|ch| strike.glyph(ch).is_some()))
    }

    /// Paint at a snapped output-pixel origin. The caller names the slot of the laid-out sheet.
    pub fn paint(
        &self,
        output: &mut crate::PaintListBuilder,
        sheet: u32,
        origin: [f64; 2],
        fill: [f32; 4],
        outline: [f32; 4],
    ) {
        let origin = origin.map(f64::round);
        for row in self.rows(sheet, origin, fill, outline) {
            output.push(row);
        }
    }

    /// Sprite frame rows for a run. The frame mapping converts cooked indices to handles if the
    /// scene uses named frames. For world rows, position and scale may be transformed by the game.
    #[expect(
        clippy::cast_precision_loss,
        reason = "fitted glyph coordinates are bounded by the output extent"
    )]
    pub fn rows(
        &self,
        sheet: u32,
        origin: [f64; 2],
        fill: [f32; 4],
        outline: [f32; 4],
    ) -> impl Iterator<Item = SpriteRow> + '_ {
        let scale = [self.magnification as f32; 2];
        let row = move |glyph: &RunGlyph, frame, tint| {
            let position = std::array::from_fn(|axis| origin[axis] + glyph.pen[axis] as f64);
            let mut row = SpriteRow::new(frame, position);
            row.sheet = sheet;
            row.scale = scale;
            row.tint = tint;
            row
        };
        self.glyphs
            .iter()
            .filter_map(move |glyph| Some(row(glyph, glyph.outline?, outline)))
            .chain(
                self.glyphs
                    .iter()
                    .map(move |glyph| row(glyph, glyph.frame, fill)),
            )
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "pixel magnification is validated as a bounded whole number"
)]
fn select(font: &FontProduct, options: TextOptions) -> Result<(FontStrike<'_>, u32), TextError> {
    if !(1..=3).contains(&options.scale) {
        return Err(TextError::Scale(options.scale));
    }
    let size_error = || TextError::Size {
        points: options.points,
        scale: options.scale,
    };
    if let [size] = font.sizes()
        && size.pixel == 1
    {
        let multiple = options.points / size.points;
        if !multiple.is_finite() || !(1.0..=256.0).contains(&multiple) || multiple.fract() != 0.0 {
            return Err(size_error());
        }
        let strike = font.strike(size.points, 1).ok_or_else(size_error)?;
        return Ok((strike, multiple as u32 * options.scale));
    }
    if font.sheet(options.scale).is_none() {
        return Err(TextError::Scale(options.scale));
    }
    Ok((
        font.strike(options.points, options.scale)
            .ok_or_else(size_error)?,
        1,
    ))
}

#[derive(Clone, Copy)]
struct Glyph {
    span: usize,
    ch: char,
    entry: FontGlyph,
    advance: i64,
    bounds: [i64; 4],
}

#[derive(Clone, Copy, Default)]
struct Line {
    /// The span and the character it ends with.
    tail: Option<(usize, char)>,
    pen: i64,
    bounds: [i64; 4],
}

impl Line {
    fn width(self) -> i64 {
        self.bounds[2].max(self.pen) - self.bounds[0]
    }
}

/// Where a run's glyphs come from: a cooked size, or a face at a pixel size.
#[derive(Clone, Copy)]
enum Strike<'a> {
    Cooked(FontStrike<'a>),
    Face(&'a Face, FaceText),
    Picture([u32; 2], FaceText),
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "a face's glyphs are placed on whole pixels of a small em"
)]
impl Strike<'_> {
    fn has(&self, ch: char) -> bool {
        match self {
            Self::Cooked(strike) => strike.glyph(ch).is_some(),
            Self::Face(face, _) => face.has(ch),
            Self::Picture(..) => false,
        }
    }

    const fn sheet_scale(&self) -> u32 {
        match self {
            Self::Cooked(strike) => strike.metrics.scale,
            Self::Face(..) | Self::Picture(..) => 1,
        }
    }

    /// Ascent, descent and gap before magnification.
    fn line(&self) -> [f32; 3] {
        match self {
            Self::Cooked(strike) => {
                let metrics = strike.metrics;
                [metrics.ascent, metrics.descent, metrics.gap]
            }
            Self::Face(face, set) => {
                [face.ascent(), face.descent(), set.leading].map(|ems| ems * set.pixels as f32)
            }
            Self::Picture(..) => [0.0; 3],
        }
    }

    fn widest_digit(&self) -> i32 {
        match self {
            Self::Cooked(strike) => strike.metrics.widest_digit,
            Self::Face(face, set) => {
                ((face.widest_digit() + set.tracking) * set.pixels as f32).round() as i32
            }
            Self::Picture(..) => 0,
        }
    }

    fn compose(&self, base: char, mark: char) -> Option<char> {
        let scalar = match self {
            Self::Cooked(strike) => {
                let compositions = strike.compositions;
                let i = compositions
                    .binary_search_by_key(&[u32::from(base), u32::from(mark)], |entry| entry.pair)
                    .ok()?;
                char::from_u32(compositions[i].scalar)?
            }
            Self::Face(..) => crate::compose::composed(base, mark)?,
            Self::Picture(..) => return None,
        };
        self.has(scalar).then_some(scalar)
    }

    /// The character's frame and advance, or the missing glyph's.
    fn entry(&self, ch: char) -> (FontGlyph, bool) {
        match self {
            Self::Cooked(strike) => {
                let entry = strike.glyph(ch).filter(|entry| entry.scalar != 0);
                (entry.copied().unwrap_or(strike.glyphs[0]), entry.is_none())
            }
            Self::Face(face, set) => {
                let entry = face.entry(ch);
                let glyph = FontGlyph {
                    scalar: u32::from(ch),
                    frame: entry.frame,
                    outline: NO_OUTLINE,
                    advance: ((entry.advance + set.tracking) * set.pixels as f32).round() as i32,
                };
                (glyph, entry.missing)
            }
            Self::Picture([width, _], _) => {
                let glyph = FontGlyph {
                    scalar: u32::from(ch),
                    frame: PICTURE,
                    outline: NO_OUTLINE,
                    advance: i32::try_from(*width).unwrap_or(i32::MAX),
                };
                (glyph, false)
            }
        }
    }

    /// A drawn frame's box from the pen before magnification.
    fn frame(&self, index: u32, ch: char) -> Option<[f64; 4]> {
        match self {
            Self::Cooked(strike) => strike.frame(index).map(|frame| {
                let start = std::array::from_fn::<_, 2, _>(|axis| {
                    f64::from(frame.trim[axis]) - f64::from(frame.pivot[axis])
                });
                let end = |axis: usize| start[axis] + f64::from(frame.size[axis]);
                [start[0], start[1], end(0), end(1)]
            }),
            Self::Face(face, set) => (index != NO_OUTLINE).then(|| {
                face.entry(ch)
                    .bounds
                    .map(|ems| f64::from(ems * set.pixels as f32))
            }),
            Self::Picture([width, height], set) => (index != NO_OUTLINE).then(|| {
                // A capital letter is about seven tenths of an em high.
                let middle = f64::from(set.pixels) * -0.35;
                let half = f64::from(*height) / 2.0;
                [0.0, middle - half, f64::from(*width), middle + half]
            }),
        }
    }

    fn kerning(&self, first: char, second: char) -> i32 {
        match self {
            Self::Cooked(strike) => {
                let pair = [u32::from(first), u32::from(second)];
                strike
                    .kerning
                    .binary_search_by_key(&pair, |entry| entry.pair)
                    .map_or(0, |index| strike.kerning[index].pixels)
            }
            Self::Face(face, set) => {
                let [first, second] = [first, second].map(|ch| face.entry(ch).frame);
                (face.kerning(first, second) * set.pixels as f32).round() as i32
            }
            Self::Picture(..) => 0,
        }
    }
}

struct Layout<'a> {
    /// One for each span of the text.
    strikes: Vec<Strike<'a>>,
    options: TextOptions,
    magnification: u32,
    glyphs: Vec<RunGlyph>,
    missing: usize,
    size: [i64; 2],
    elided: bool,
    digit_bounds: Vec<Option<[i64; 4]>>,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "line and frame bounds round outward to whole pixels"
)]
impl Layout<'_> {
    fn shape<'t>(&mut self, spans: impl Iterator<Item = &'t str>) {
        let [width, height] = self.options.extent.map(i64::from);
        let scale = self.magnification as f32;
        let [ascent, descent, gap] = self
            .strikes
            .iter()
            .fold([0.0_f32; 3], |line, strike| {
                let next = strike.line();
                std::array::from_fn(|at| line[at].max(next[at]))
            })
            .map(|length| length * scale);
        let line_ascent = ascent.ceil() as i64;
        let line_descent = descent.ceil() as i64;
        let mut paragraphs = vec![Vec::new()];
        for (span, text) in spans.enumerate() {
            for (at, paragraph) in text.split('\n').enumerate() {
                if at > 0 {
                    paragraphs.push(Vec::new());
                }
                let glyphs = self.characters(span, paragraph);
                if let Some(last) = paragraphs.last_mut() {
                    last.extend(glyphs);
                }
            }
        }
        // Keep one baseline inset for the run, including accents and strokes that
        // extend above or below the font's nominal line metrics.
        let (ascent, descent) = paragraphs
            .iter()
            .flatten()
            .fold((line_ascent, line_descent), |(ascent, descent), glyph| {
                (ascent.max(-glyph.bounds[1]), descent.max(glyph.bounds[3]))
            });
        let spacing = (ascent + descent + gap.round() as i64).max(1);
        let mut baseline = ascent;
        let mut paragraphs = paragraphs.drain(..).peekable();
        while let Some(glyphs) = paragraphs.next() {
            if baseline + descent > height {
                self.elided = true;
                break;
            }
            let mut rest = glyphs.as_slice();
            loop {
                let (mut fit, mut resume) = self.fit(rest, width, baseline, height);
                let more = resume < rest.len() || paragraphs.peek().is_some();
                let last_line = baseline + spacing + descent > height;
                if fit < rest.len() && (!self.options.wrap || last_line || resume == 0)
                    || more && last_line
                {
                    self.elided = true;
                    let shortened = self.elide(rest, width, baseline, height);
                    self.place(&shortened, baseline, width, descent);
                    baseline += spacing;
                    break;
                }
                if fit == rest.len() {
                    resume = fit;
                } else {
                    while fit > 0 && rest[fit - 1].ch == ' ' {
                        fit -= 1;
                    }
                }
                self.place(&rest[..fit], baseline, width, descent);
                baseline += spacing;
                if resume == rest.len() {
                    break;
                }
                rest = &rest[resume..];
            }
        }
    }

    fn characters(&mut self, span: usize, text: &str) -> Vec<Glyph> {
        let mut characters = text.chars().peekable();
        let mut glyphs = Vec::new();
        while let Some(base) = characters.next() {
            let composed = characters
                .peek()
                .and_then(|&mark| self.strikes[span].compose(base, mark));
            if composed.is_some() {
                characters.next();
            }
            let (glyph, missing) = self.glyph(span, composed.unwrap_or(base));
            self.missing += usize::from(missing);
            glyphs.push(glyph);
        }
        glyphs
    }

    fn glyph(&self, span: usize, ch: char) -> (Glyph, bool) {
        let strike = &self.strikes[span];
        let (mut entry, missing) = strike.entry(ch);
        if !self.options.outlined {
            entry.outline = NO_OUTLINE;
        }
        let digit = self.options.tabular_digits && ch.is_ascii_digit() && !missing;
        let advance = if digit {
            strike.widest_digit()
        } else {
            entry.advance
        };
        let mut bounds = [0; 4];
        for frame in [entry.frame, entry.outline]
            .into_iter()
            .filter_map(|index| strike.frame(index, ch))
        {
            let scale = f64::from(self.magnification);
            for axis in 0..2 {
                bounds[axis] = bounds[axis].min((frame[axis] * scale).floor() as i64);
                bounds[axis + 2] = bounds[axis + 2].max((frame[axis + 2] * scale).ceil() as i64);
            }
        }
        (
            Glyph {
                span,
                ch,
                entry,
                advance: i64::from(advance) * i64::from(self.magnification),
                bounds: if digit {
                    self.digit_bounds[span].unwrap_or(bounds)
                } else {
                    bounds
                },
            },
            missing,
        )
    }

    fn kerning(&self, first: Option<(usize, char)>, (span, second): (usize, char)) -> i64 {
        let Some((_, first)) = first.filter(|(before, _)| *before == span) else {
            return 0;
        };
        if self.options.tabular_digits && (first.is_ascii_digit() || second.is_ascii_digit()) {
            return 0;
        }
        i64::from(self.strikes[span].kerning(first, second)) * i64::from(self.magnification)
    }

    fn append(&self, mut line: Line, glyph: Glyph) -> (Line, i64) {
        let pen = line.pen + self.kerning(line.tail, (glyph.span, glyph.ch));
        let [left, top, right, bottom] = glyph.bounds;
        line.bounds[0] = line.bounds[0].min(pen + left);
        line.bounds[1] = line.bounds[1].min(top);
        line.bounds[2] = line.bounds[2].max(pen + right);
        line.bounds[3] = line.bounds[3].max(bottom);
        line.tail = Some((glyph.span, glyph.ch));
        line.pen = pen + glyph.advance;
        (line, pen)
    }

    fn fits(line: Line, width: i64, baseline: i64, height: i64) -> bool {
        line.width() <= width
            && baseline + line.bounds[1] >= 0
            && baseline + line.bounds[3] <= height
    }

    fn fit(&self, glyphs: &[Glyph], width: i64, baseline: i64, height: i64) -> (usize, usize) {
        let mut line = Line::default();
        let mut space = None;
        for (index, &glyph) in glyphs.iter().enumerate() {
            if glyph.ch == ' ' && index > 0 {
                space = Some(index);
            }
            line = self.append(line, glyph).0;
            if !Self::fits(line, width, baseline, height) {
                return if self.options.wrap
                    && let Some(space) = space
                {
                    (space, space + 1)
                } else if self.options.wrap && !matches!(self.strikes[0], Strike::Cooked(_)) {
                    // One word longer than the line goes on in the next.
                    (index.max(1), index.max(1))
                } else {
                    (index, 0)
                };
            }
        }
        (glyphs.len(), glyphs.len())
    }

    fn elide(&self, glyphs: &[Glyph], width: i64, baseline: i64, height: i64) -> Vec<Glyph> {
        let ellipsis = self.glyph(0, '…').0;
        let middle = self.options.elision == Elision::Middle;
        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut start = 0;
        let mut end = glyphs.len();
        let mut prefix = Line::default();
        let mut suffix = Line::default();
        let mut next = None;
        while start < end {
            let append_left = !middle || left.len() <= right.len();
            let (head, tail, next_ch) = if append_left {
                (self.append(prefix, glyphs[start]).0, suffix, next)
            } else {
                let item = glyphs[end - 1];
                (
                    prefix,
                    self.prepend(item, suffix, next),
                    Some((item.span, item.ch)),
                )
            };
            let mark = self.append(head, ellipsis).0;
            let joined = self.join(mark, tail, next_ch);
            if !Self::fits(joined, width, baseline, height) {
                break;
            }
            prefix = head;
            suffix = tail;
            next = next_ch;
            if append_left {
                left.push(glyphs[start]);
                start += 1;
            } else {
                end -= 1;
                right.push(glyphs[end]);
            }
        }
        if Self::fits(
            self.append(Line::default(), ellipsis).0,
            width,
            baseline,
            height,
        ) {
            left.push(ellipsis);
            left.extend(right.into_iter().rev());
        }
        left
    }

    fn prepend(&self, item: Glyph, tail: Line, next: Option<(usize, char)>) -> Line {
        self.join(self.append(Line::default(), item).0, tail, next)
    }

    fn join(&self, mut head: Line, tail: Line, next: Option<(usize, char)>) -> Line {
        if let Some(next) = next {
            let offset = head.pen + self.kerning(head.tail, next);
            head.pen = offset + tail.pen;
            head.bounds[0] = head.bounds[0].min(offset + tail.bounds[0]);
            head.bounds[2] = head.bounds[2].max(offset + tail.bounds[2]);
            head.bounds[1] = head.bounds[1].min(tail.bounds[1]);
            head.bounds[3] = head.bounds[3].max(tail.bounds[3]);
            head.tail = tail.tail;
        }
        head
    }

    fn place(&mut self, glyphs: &[Glyph], baseline: i64, width: i64, descent: i64) {
        let start = self.glyphs.len();
        let mut line = Line::default();
        for &glyph in glyphs {
            let (updated, pen) = self.append(line, glyph);
            let drop = if glyph.entry.frame == PICTURE {
                glyph.bounds[1]
            } else {
                0
            };
            self.glyphs.push(RunGlyph {
                frame: glyph.entry.frame,
                outline: (glyph.entry.outline != NO_OUTLINE).then_some(glyph.entry.outline),
                pen: [pen, baseline + drop],
                span: u32::try_from(glyph.span).unwrap_or(u32::MAX),
            });
            line = updated;
        }
        self.size[0] = self.size[0].max(line.width());
        self.size[1] = baseline + descent;
        let margin = width - line.width();
        let align = match self.options.alignment {
            Alignment::Left => 0,
            Alignment::Centre => margin / 2,
            Alignment::Right => margin,
        };
        for item in &mut self.glyphs[start..] {
            item.pen[0] += align - line.bounds[0];
        }
    }
}
