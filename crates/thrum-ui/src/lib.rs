//! An internal part of [Thrum](https://github.com/ryannel/Thrum), not a standalone API.
//!
//! Interface paint lists in output pixels.

use std::sync::Arc;

mod atlas;
mod compose;
mod face;
mod input;
mod spoken;
mod text;
mod tree;
pub use atlas::{Atlas, Mark};
pub use face::{Face, FaceError};
pub use input::{
    Button, ButtonState, Contact, Direction, Disposition, Event, Held, InputLayout, Intent, Routed,
    Router, Routing, Scope, TextSource,
};
pub use spoken::{Ask, Spoken, SpokenPart, SpokenRole};
pub use text::{Alignment, Elision, FaceText, RunGlyph, Span, TextError, TextOptions, TextRun};
pub use tree::{
    Anchor, Axis, Box2, Font, Image, Insets, Marks, Node, NodeId, NodeKind, PaintInputs, Shadow,
    Size, SizeRule, Text, Tree, TreeError, TreeStats, Viewport,
};

pub use thrum_render::sprite::{
    GlyphSheet, InterfaceConfig, InterfaceSheets, PaintClip, PaintList, PaintStamp, Plate,
    SpriteRow,
};

/// Build rows in drawing order for one output extent.
pub struct PaintListBuilder {
    extent: [u32; 2],
    rows: Vec<SpriteRow>,
    stamp: Option<PaintStamp>,
}

impl PaintListBuilder {
    /// Start an empty paint list for this frame's layout extent.
    pub const fn new(extent: [u32; 2]) -> Self {
        Self {
            extent,
            rows: Vec::new(),
            stamp: None,
        }
    }

    /// Bind this list to the publication and scale it was laid out from.
    pub const fn stamp(&mut self, stamp: PaintStamp) {
        self.stamp = Some(stamp);
    }

    /// Paint a row above all previously added rows.
    pub fn push(&mut self, row: SpriteRow) {
        self.rows.push(row);
    }

    /// Freeze the paint list so a game can retain and reuse it across frames.
    #[must_use]
    pub fn finish(self) -> PaintList {
        PaintList {
            extent: self.extent,
            stamp: self.stamp,
            rows: self.rows.into(),
            clips: Arc::default(),
            glyphs: None,
        }
    }
}
