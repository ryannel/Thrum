//! Pictures and the cells of a hotbar or an inventory.

use thrum_ui::Plate;

use crate::{
    SpriteAsset,
    frame::ui::{Align, Cell, Control, Picture, Works, linear},
};

use super::{Backing, Block, Column, Draw, Held, Identity, Type, length, values::blend};

impl Column<'_> {
    /// The box a picture stands in: its longer side is as long as it says, where there is room.
    pub(super) fn picture_size(&self, picture: &Picture, most: f64) -> [f64; 2] {
        let long = self.px(f64::from(picture.size)).max(1.0);
        self.shaped(picture.asset, [long.min(most), long])
    }

    /// The largest box of a picture's shape inside this one. It is square until the picture is here.
    fn shaped(&self, picture: SpriteAsset, [wide, high]: [f64; 2]) -> [f64; 2] {
        let [across, down] = self.art.size(picture).unwrap_or([1.0; 2]).map(f64::from);
        let scale = (wide / across).min(high / down);
        [across * scale, down * scale].map(|side| side.round().max(1.0))
    }

    #[expect(
        clippy::unused_self,
        reason = "it reads as the other parts of a column do"
    )]
    pub(super) const fn fitted(&self, asset: SpriteAsset, tint: [f32; 4], turned: f32) -> Draw {
        Draw::Picture {
            asset,
            tint,
            turned,
        }
    }

    /// The width a control's picture takes, the space after it included, and its height.
    pub(super) fn icon(&self, control: &Control) -> Option<[f64; 2]> {
        let picture = control.icon?;
        let (high, gap) = if control.detail.is_some() {
            (40.0, 12.0)
        } else {
            (22.0, 9.0)
        };
        let high = self.px(high);
        let [wide, high] = self.shaped(picture, [1.6 * high, high]);
        Some([wide + self.px(gap), high])
    }

    pub(super) fn slot_side(&self, control: &Control) -> f64 {
        match &control.works {
            Works::Slot(cell) => self.px(f64::from(cell.size)),
            _ => 0.0,
        }
    }

    /// One cell: its ground, its picture, and round them what is said of it.
    pub(super) fn slot(
        &self,
        kind: &mut Type,
        (control, cell): (&Control, &Cell),
        held: Held,
        width: f64,
    ) -> Block {
        let mut block = Block::default();
        let side = self.slot_side(control).min(width).max(1.0);
        let whole = [0.0, 0.0, side, side];
        let key = |part: u8| Identity::Control(control.id, part);
        let button = Draw::Button {
            enabled: control.enabled,
            within: None,
        };
        block.push(key(0), whole, button);
        let theme = self.theme;
        let radius = (self.corner() * 0.8).min(length(side / 2.0));
        let accent = linear(theme.accent);
        let ink = linear(theme.ink);
        let edge = linear(theme.border);
        let dim = if control.enabled { 1.0 } else { 0.4 };
        let ground = theme
            .skins
            .slot
            .and_then(|skin| self.skinned(skin, [1.0, 1.0, 1.0, dim]));
        let ground = ground.unwrap_or_else(|| {
            let panel = linear(theme.panel);
            let plain = if self.bare {
                [panel[0], panel[1], panel[2], 0.72]
            } else {
                [ink[0], ink[1], ink[2], 0.07]
            };
            let lit = [accent[0], accent[1], accent[2], 0.45];
            let fill = blend(plain, lit, held.lit * 0.6);
            Draw::Plate(
                Plate {
                    radius,
                    fill: [fill[0], fill[1], fill[2], fill[3] * dim.max(0.6)],
                    border: self.border(),
                    edge: [edge[0], edge[1], edge[2], edge[3].max(0.16) * dim],
                    ..Plate::default()
                },
                self.bare.then(|| self.shadow(8.0, 0.3)),
            )
        });
        block.push(key(1), whole, ground);
        if let Some(picture) = cell.picture {
            let room = side - 2.0 * (side * 0.12).round();
            let [wide, high] = self.shaped(picture, [room, room]);
            let at = [(side - wide) / 2.0, (side - high) / 2.0].map(f64::round);
            let [r, g, b, a] = linear(cell.tint);
            let faint = if cell.count == Some(0) { 0.35 } else { dim };
            let draw = self.fitted(picture, [r, g, b, a * faint], 0.0);
            block.push(key(2), [at[0], at[1], wide, high], draw);
        }
        if cell.cooling > 0.0 {
            let shade = Plate {
                radius,
                fill: [0.0, 0.002, 0.008, 0.68],
                swept: 1.0 - cell.cooling,
                ..Plate::default()
            };
            block.push(key(3), whole, Draw::Plate(shade, None));
        }
        let ring = |grown: f64, border: f64, edge: [f32; 4]| {
            let plate = Plate {
                radius: radius + length(grown),
                fill: [0.0; 4],
                border: length(border),
                edge,
                ..Plate::default()
            };
            let size = 2.0f64.mul_add(grown, side);
            ([-grown, -grown, size, size], Draw::Plate(plate, None))
        };
        if cell.selected {
            let (rect, draw) = ring(0.0, self.px(2.0).max(2.0), [ink[0], ink[1], ink[2], 0.95]);
            block.push(key(4), rect, draw);
        }
        if held.lit > 0.0 {
            // Round it, so that it shows on the one in hand too, and against any picture.
            let bright = blend(accent, [1.0; 4], 0.35);
            let out = self.px(3.0).max(2.0);
            let (rect, draw) = ring(out, out, [bright[0], bright[1], bright[2], held.lit]);
            block.push(key(5), rect, draw);
        }
        if let Some(count) = cell.count.filter(|count| *count > 1) {
            let set = kind.set(
                &count.to_string(),
                self.strong(13.0),
                1e6,
                Align::Left,
                true,
            );
            let [wide, tall] = set.size();
            let at = [side - wide - self.px(5.0), side - tall - self.px(2.0)];
            let marks = kind.marks(&set, [1.0, 1.0, 1.0, dim], true);
            block.push(key(6), [at[0], at[1], wide, tall], Draw::Marks(marks));
        }
        if let Some(prompt) = &cell.prompt {
            let small = Self {
                unit: self.unit * 0.68,
                bare: false,
                ..*self
            };
            let caps = small.caps_alone(kind, prompt);
            let mut part = 8;
            for item in caps.items {
                let [x, y, wide, high] = item.rect;
                // It hangs over the corner, off the picture.
                let at = [x - self.px(4.0), y - self.px(5.0), wide, high];
                block.push(key(part), at, item.draw);
                part = part.saturating_add(1);
            }
        }
        block.size = [side, side];
        self.press_in(&mut block, held);
        block
    }

    /// The theme's own plate or picture behind something pressed.
    pub(super) fn button_skin(&self, held: Held, enabled: bool) -> Option<Draw> {
        let skin = self.theme.skins.button?;
        let shade = 0.3_f32.mul_add(-held.sunk, 1.0);
        let tint = [shade, shade, shade, if enabled { 1.0 } else { 0.5 }];
        let backing = Backing {
            tint,
            skin: Some(skin),
        };
        backing
            .skin
            .and_then(|skin| self.skinned(skin, backing.tint))
    }
}
