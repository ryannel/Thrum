//! Frames and names over the picture, round what somebody points at.

use std::sync::Arc;

use thrum_ui::{PaintList, Plate, SpriteRow};

use super::{
    Display,
    layout::{Type, Voice},
};
use crate::{
    dev::pointing::{By, Mark},
    frame::ui::Align,
};

/// Under a frame and its name, so that they show on any picture.
const DARK: [f32; 4] = [0.004, 0.006, 0.012, 0.82];
const WHITE: [f32; 4] = [0.95, 0.96, 1.0, 1.0];

/// The colour of whoever points: the pointer's, the person's choice, and the agent's.
const fn colour(by: By) -> [f32; 4] {
    match by {
        By::Hover => [0.3, 0.75, 1.0, 1.0],
        By::Person | By::Notice => [1.0, 1.0, 1.0, 1.0],
        By::Agent => [1.0, 0.42, 0.06, 1.0],
    }
}

/// Rows on their way to the end of a paint list.
struct Over<'a> {
    kind: &'a mut Type,
    rows: Vec<SpriteRow>,
    extent: [f64; 2],
    pixels: u32,
}

#[expect(clippy::cast_possible_truncation, reason = "sizes of a picture")]
fn short(size: [f64; 2]) -> [f32; 2] {
    size.map(|side| side as f32)
}

impl Over<'_> {
    fn plate(&mut self, [left, top]: [f64; 2], size: [f64; 2], plate: Plate) {
        if size.iter().all(|side| *side > 0.0) {
            self.rows
                .push(plate.row(0, [left.round(), top.round()], short(size)));
        }
    }

    /// Letters with a dark plate under them, held inside the picture.
    fn name(&mut self, text: &str, at: [f64; 2], tint: [f32; 4]) {
        let voice = Voice {
            heading: false,
            pixels: self.pixels,
        };
        let set = self
            .kind
            .set(text, voice, self.extent[0], Align::Left, false);
        let [width, height] = set.size();
        let pad = f64::from(self.pixels) * 0.4;
        let size = [width + 2.0 * pad, height + pad];
        let at: [f64; 2] = std::array::from_fn(|axis| {
            at[axis]
                .min(self.extent[axis] - size[axis])
                .max(0.0)
                .round()
        });
        self.plate(
            at,
            size,
            Plate {
                radius: 4.0,
                fill: DARK,
                ..Plate::default()
            },
        );
        let letters = self.kind.marks(&set, tint, false);
        self.rows.extend(letters.glyphs.iter().map(|letter| {
            let place = [
                at[0] + pad + letter.offset[0],
                at[1] + pad / 2.0 + letter.offset[1],
            ];
            let mut row = SpriteRow::new(letter.frame, place);
            row.scale = [letter.stretch; 2];
            row.tint = tint;
            row
        }));
    }

    /// A line for whoever plays, in the middle and under the one that says they point.
    fn notice(&mut self, text: &str) {
        let voice = Voice {
            heading: false,
            pixels: self.pixels,
        };
        let set = self
            .kind
            .set(text, voice, self.extent[0], Align::Left, false);
        let at = [
            (self.extent[0] - set.size()[0]) / 2.0,
            f64::from(self.pixels) * 2.0,
        ];
        self.name(text, at, colour(By::Notice));
    }

    fn mark(&mut self, mark: &Mark) {
        if mark.by == By::Notice {
            return self.notice(&mark.label);
        }
        let tint = colour(mark.by);
        let line = f64::from(self.pixels) / 8.0;
        let tall = f64::from(self.pixels) * 1.8;
        let Some(bounds) = mark.bounds else {
            // What fills the picture, such as the sky, is named where it was pointed at.
            if let Some(at) = mark.at {
                let at = at.map(|axis| f64::from(axis) + tall / 2.0);
                self.name(&mark.label, at, tint);
            }
            return;
        };
        let [left, top, right, bottom] = bounds.map(f64::from);
        let inside = left < self.extent[0] && top < self.extent[1] && right > 0.0 && bottom > 0.0;
        if !inside {
            return;
        }
        let edge = |axis: usize, at: f64| at.clamp(0.0, self.extent[axis]);
        let from = [edge(0, left - line), edge(1, top - line)];
        let to = [edge(0, right + line), edge(1, bottom + line)];
        let size = [to[0] - from[0], to[1] - from[1]];
        for (grown, edge, border) in [(line / 2.0, DARK, line * 2.0), (0.0, tint, line)] {
            #[expect(clippy::cast_possible_truncation, reason = "a line's width")]
            let plate = Plate {
                radius: 3.0,
                edge,
                border: border as f32,
                ..Plate::default()
            };
            let at = from.map(|start| start - grown);
            self.plate(at, size.map(|side| side + 2.0 * grown), plate);
        }
        let above = from[1] - tall;
        let at = [from[0], if above >= 0.0 { above } else { to[1] }];
        self.name(&mark.label, at, tint);
    }
}

impl Display {
    /// Paint the marks over a paint list, or over a picture without one.
    pub(in crate::game::play::hosted) fn mark(
        &mut self,
        paint: Option<PaintList>,
        extent: [u32; 2],
        marks: &[Mark],
        pointing: bool,
    ) -> Option<PaintList> {
        if marks.is_empty() && !pointing {
            return paint;
        }
        let (scale, _) = self.scale_and_insets();
        let mut over = Over {
            kind: &mut self.kind,
            rows: Vec::new(),
            extent: extent.map(f64::from),
            pixels: (14 * scale).max(extent[1].min(extent[0]) / 50),
        };
        for mark in marks {
            over.mark(mark);
        }
        if pointing {
            let middle = over.extent[0] / 2.0 - f64::from(over.pixels) * 10.0;
            over.name(
                "Point at a thing. Click to choose it, Esc to play",
                [middle, 0.0],
                WHITE,
            );
        }
        let rows = over.rows;
        let sheet = self.kind.atlas.sheet();
        if paint.is_none() {
            self.kind.forget_unused();
        }
        let under = paint.as_ref().map_or(&[][..], |paint| &paint.rows);
        Some(PaintList {
            extent: paint.as_ref().map_or(extent, |paint| paint.extent),
            stamp: paint.as_ref().and_then(|paint| paint.stamp),
            rows: under.iter().copied().chain(rows).collect(),
            clips: paint
                .as_ref()
                .map_or_else(Default::default, |paint| Arc::clone(&paint.clips)),
            glyphs: Some(sheet),
        })
    }
}
