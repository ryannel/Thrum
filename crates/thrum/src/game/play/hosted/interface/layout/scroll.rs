//! A column taller than the room it has: its title stays, and what is under it scrolls.
//!
//! Nothing is cut with a knife's edge. A row that leaves its part of the picture fades within the
//! space that rows keep between them, so it is gone before it stands on the title.

use std::sync::Arc;

use thrum_ui::{Mark, Marks, Plate};

use crate::frame::ui::{Element, Group, Place, Works};

use super::{Block, Draw, Grip, Identity, Item, Line, Part};

/// Which column: its place, and a number for its title and open page, so that another menu or
/// page begins at its top.
pub(in super::super) type BandKey = (Place, u64);

/// The part of a column that scrolls.
#[derive(Clone, Debug, PartialEq)]
pub(in super::super) struct Band {
    pub(in super::super) key: BandKey,
    /// Where it can be seen, left, top, width and height in output pixels.
    pub(in super::super) view: [f64; 4],
    /// How far it can be scrolled, and how far it is.
    pub(in super::super) most: f64,
    pub(in super::super) at: f64,
    /// Each control in it, and its top and bottom from the top of what scrolls.
    pub(in super::super) rows: Vec<(u64, [f64; 2])>,
}

pub(super) fn key(place: Place, groups: &[(usize, &Group)]) -> BandKey {
    let head = groups.iter().find_map(|(_, group)| {
        group.elements.iter().find_map(|element| match element {
            Element::Text(text, rank, _) if rank.heading() => Some(text.as_str()),
            _ => None,
        })
    });
    let page = groups.iter().find_map(|(_, group)| {
        group.elements.iter().find_map(|element| match element {
            Element::Control(control) => match &control.works {
                Works::Tabs(_, open) => Some(*open),
                _ => None,
            },
            _ => None,
        })
    });
    (place, crate::frame::ui::key_id((head, page)))
}

impl Block {
    /// Hold it to `tall`, with its middle moved up by `offset`.
    pub(super) fn scroll(
        mut self,
        key: BandKey,
        tall: f64,
        offset: f64,
        unit: f64,
        ink: [f32; 4],
    ) -> Self {
        let most = (self.size[1] - tall).max(0.0);
        let px = |points: f64| (points * unit).round();
        let content = |items: &[Item]| {
            let mut drawn = items
                .iter()
                .filter(|item| !matches!(item.key, Identity::Panel(..)));
            let first = drawn.next().map_or(0.0, |item| item.rect[1]);
            let last = drawn.fold(first, |last, item| last.max(item.rect[1] + item.rect[3]));
            [first, last]
        };
        let [mut start, mut end] = self.scrolls.unwrap_or([0.0, self.size[1]]);
        if end - most - start < px(96.0) {
            // The title and the foot would leave no room, so they scroll too.
            [start, end] = content(&self.items);
        }
        let at = offset.clamp(0.0, most).round();
        let view = [0.0, start, self.size[0], (end - most - start).max(1.0)];
        let fade = px(14.0).max(1.0);
        let shown = |rect: [f64; 4]| {
            let out = (view[1] - rect[1]).max(rect[1] + rect[3] - view[1] - view[3]);
            strength(out, fade)
        };
        // One panel stays and is only shorter. Several are part of what scrolls.
        let panels = |item: &&Item| matches!(item.key, Identity::Panel(..));
        let one_panel = self.items.iter().filter(panels).count() == 1;
        let moved = |rect: [f64; 4]| {
            let [x, y, wide, high] = rect;
            if y + high <= start + 0.5 {
                (rect, false)
            } else if y >= end - 0.5 {
                ([x, y - most, wide, high], false)
            } else {
                ([x, y - at, wide, high], true)
            }
        };
        let mut rows = Vec::new();
        let mut row = (0, 1.0);
        let mut items = Vec::with_capacity(self.items.len());
        for mut item in std::mem::take(&mut self.items) {
            if one_panel && matches!(item.key, Identity::Panel(..)) {
                item.rect[3] -= most;
                items.push(item);
                continue;
            }
            let (rect, scrolls) = moved(item.rect);
            if !scrolls {
                items.push(Item { rect, ..item });
                continue;
            }
            if let (Identity::Control(id, 0), Draw::Button { within, .. }) =
                (item.key, &mut item.draw)
            {
                *within = Some(view);
                rows.push((
                    id,
                    [item.rect[1] - start, item.rect[1] + item.rect[3] - start],
                ));
                row = (id, shown(rect));
                // It keeps its place while it is out of sight, for the keys to reach.
                items.push(Item { rect, ..item });
                continue;
            }
            let own = match item.key {
                Identity::Control(id, _) if id == row.0 => Some(row.1),
                _ => None,
            };
            faded(&mut items, Item { rect, ..item }, own, (&view, fade));
        }
        self.items = items;
        for line in &mut self.lines {
            let (rect, scrolls) = moved(line.rect);
            *line = Line {
                rect,
                scrolls,
                ..line.clone()
            };
        }
        self.grips = std::mem::take(&mut self.grips)
            .into_iter()
            .map(|grip| {
                let rect = match &grip.part {
                    Part::Track(rect) | Part::Before(rect) => *rect,
                    Part::Pages(rects) => rects.first().copied().unwrap_or_default(),
                };
                let by = moved(rect).0[1] - rect[1];
                Grip::shifted(grip, [0.0, by])
            })
            .collect();
        self.size[1] -= most;
        // A thumb at the side says there is more, and how much.
        let across = px(3.0).max(2.0);
        let x = if one_panel {
            self.size[0] - px(8.0) - across / 2.0
        } else {
            self.size[0] + px(6.0)
        };
        let whole = view[3] + most;
        let high = (view[3] * view[3] / whole)
            .max(px(24.0))
            .min(view[3])
            .round();
        let down = ((view[3] - high) * at / most.max(1.0)).round();
        let [r, g, b, _] = ink;
        for (part, rect, strength) in [
            (0, [x, view[1], across, view[3]], 0.10),
            (1, [x, view[1] + down, across, high], 0.55),
        ] {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a thumb is a few pixels across"
            )]
            let plate = Plate {
                radius: (across / 2.0) as f32,
                fill: [r, g, b, strength],
                ..Plate::default()
            };
            self.items.push(Item {
                key: Identity::Thumb(key.0, part),
                rect,
                draw: Draw::Plate(plate, None),
            });
        }
        self.band = Some(Band {
            key,
            view,
            most,
            at,
            rows,
        });
        self
    }
}

/// How strongly something is drawn that stands `out` past the edge.
#[expect(clippy::cast_possible_truncation, reason = "a share fits f32")]
fn strength(out: f64, fade: f64) -> f32 {
    (1.0 - out / fade).clamp(0.0, 1.0) as f32
}

/// Draw what can be seen of one part of the column.
fn faded(items: &mut Vec<Item>, item: Item, row: Option<f32>, (view, fade): (&[f64; 4], f64)) {
    let [_, y, _, high] = item.rect;
    let bottom = view[1] + view[3];
    let out = (view[1] - y).max(y + high - bottom);
    let dimmed = |[r, g, b, a]: [f32; 4], by: f32| [r, g, b, a * by];
    match item.draw {
        Draw::Plate(plate, shadow) => {
            let by = row.unwrap_or_else(|| strength(out, fade));
            if by > 0.0 {
                let plate = Plate {
                    fill: dimmed(plate.fill, by),
                    edge: dimmed(plate.edge, by),
                    ..plate
                };
                let shadow = shadow.map(|mut shadow| {
                    shadow.tint = dimmed(shadow.tint, by);
                    shadow
                });
                items.push(Item {
                    draw: Draw::Plate(plate, shadow),
                    ..item
                });
            }
        }
        Draw::Marks(marks) if row.is_none() && out > 0.0 => {
            // Long text fades letter by letter, a few steps of strength at the edge.
            for step in 1..=STEPS {
                let part = |glyphs: &Arc<[Mark]>| -> Arc<[Mark]> {
                    let kept = glyphs.iter().filter(|mark| {
                        let top = y + mark.offset[1];
                        let out = (view[1] - top).max(top - bottom + fade);
                        let level = (strength(out, fade) * f32::from(STEPS)).ceil();
                        level.to_bits() == f32::from(step).to_bits()
                    });
                    kept.copied().collect()
                };
                let by = f32::from(step) / f32::from(STEPS);
                let glyphs = part(&marks.glyphs);
                if glyphs.is_empty() {
                    continue;
                }
                let shade = marks
                    .shade
                    .as_ref()
                    .map(|(shade, tint, drop)| (part(shade), dimmed(*tint, by), *drop));
                items.push(Item {
                    key: match item.key {
                        Identity::Element(group, element, part) => {
                            Identity::Element(group, element, part + 64 * usize::from(step))
                        }
                        key => key,
                    },
                    rect: item.rect,
                    draw: Draw::Marks(Marks {
                        glyphs,
                        tint: dimmed(marks.tint, by),
                        shade,
                    }),
                });
            }
        }
        Draw::Marks(marks) => {
            let by = row.unwrap_or(1.0);
            if by > 0.0 {
                let shade = marks
                    .shade
                    .map(|(shade, tint, drop)| (shade, dimmed(tint, by), drop));
                items.push(Item {
                    draw: Draw::Marks(Marks {
                        tint: dimmed(marks.tint, by),
                        shade,
                        ..marks
                    }),
                    ..item
                });
            }
        }
        button @ Draw::Button { .. } => items.push(Item {
            draw: button,
            ..item
        }),
    }
}

/// Steps of strength that text fades in.
const STEPS: u8 = 6;
