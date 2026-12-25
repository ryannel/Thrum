//! A column taller than the room it has: its title stays, and what is under it scrolls.
//!
//! Nothing is cut with a knife's edge. What leaves its part of the picture fades within the space that
//! rows keep between them, so it is gone before it stands on the title.

use thrum_ui::Plate;

use crate::frame::ui::{Element, Group, Place, Works};

use super::{Block, Clip, Draw, Grip, Identity, Item, Line, Part};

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
    /// Whether it stands on something that takes the controls from play.
    pub(in super::super) over: bool,
}

/// A column that is to be held to a height.
pub(super) struct Hold {
    pub(super) key: BandKey,
    pub(super) tall: f64,
    /// How far its player has scrolled it.
    pub(super) at: f64,
    pub(super) unit: f64,
    pub(super) ink: [f32; 4],
    pub(super) frame: Frame,
}

/// What is round a column that scrolls.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Frame {
    /// The panels of a group, of which one alone stays as it is.
    Group,
    /// Nothing: it is a list inside something else, and leaves room at its right for its thumb.
    List,
}

pub(super) fn key(place: Place, groups: &[(usize, &Group)]) -> BandKey {
    let head = groups.iter().find_map(|(_, group)| {
        group.elements.iter().find_map(|element| match element {
            Element::Text(text, rank, _) if rank.heading() => Some(text.text.as_str()),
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
    /// Hold it to `tall`, with its middle moved up by as far as it is scrolled.
    pub(super) fn scroll(mut self, hold: &Hold) -> Self {
        let Hold {
            key,
            tall,
            at,
            unit,
            ink,
            frame,
        } = *hold;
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
        let [mut start, mut end] = self.scrolls.take().unwrap_or([0.0, self.size[1]]);
        if frame == Frame::List {
            [start, end] = [0.0, self.size[1]];
        } else if end - most - start < px(96.0) {
            // The title and the foot would leave no room, so they scroll too.
            [start, end] = content(&self.items);
        }
        let at = at.clamp(0.0, most).round();
        let view = [0.0, start, self.size[0], (end - most - start).max(1.0)];
        // It fades past its part, sideways well clear of a shadow or of the edge round the focus.
        let fade = px(if frame == Frame::List { 7.0 } else { 14.0 }).max(1.0);
        let aside = fade + px(if frame == Frame::List { 8.0 } else { 48.0 });
        let clip = Clip {
            rect: [
                -aside,
                start - fade,
                2.0f64.mul_add(aside, view[2]),
                2.0f64.mul_add(fade, view[3]),
            ],
            radius: 0.0,
            fade,
        };
        // One panel stays and is only shorter. Several are part of what scrolls.
        let panels = |item: &&Item| matches!(item.key, Identity::Panel(..));
        let one_panel = self.items.iter().filter(panels).count() == 1;
        let moved = |rect: [f64; 4]| {
            let [_, y, _, high] = rect;
            if y + high <= start + 0.5 {
                (0.0, false)
            } else if y >= end - 0.5 {
                (-most, false)
            } else {
                (-at, true)
            }
        };
        let mut rows = Vec::new();
        let mut items = Vec::with_capacity(self.items.len());
        for mut item in std::mem::take(&mut self.items) {
            if one_panel && matches!(item.key, Identity::Panel(..)) {
                item.rect[3] -= most;
                items.push(item);
                continue;
            }
            let (by, scrolls) = moved(item.rect);
            let mut item = item.shifted([0.0, by]);
            if !scrolls {
                items.push(item);
                continue;
            }
            if let (Identity::Control(id, 0), Draw::Button { within, .. }) =
                (item.key, &mut item.draw)
            {
                // It keeps its place while it is out of sight, for the keys to reach.
                *within = Some(within.map_or(view, |inner| shared(inner, view)));
                let top = item.rect[1] + at - start;
                rows.push((id, [top, top + item.rect[3]]));
                items.push(item);
                continue;
            }
            let [_, y, _, high] = item.rect;
            let [_, top, _, tall] = clip.rect;
            let shadow = px(36.0);
            if y - shadow < top + tall && y + high + shadow > top {
                item.clipped(clip);
                items.push(item);
            }
        }
        rows.sort_by(|a: &(u64, [f64; 2]), b| {
            a.1[0].total_cmp(&b.1[0]).then(a.1[1].total_cmp(&b.1[1]))
        });
        self.items = items;
        for line in &mut self.lines {
            let (by, scrolls) = moved(line.rect);
            line.rect[1] += by;
            *line = Line {
                scrolls: scrolls || line.scrolls,
                ..line.clone()
            };
        }
        for band in &mut self.bands {
            band.view[1] += moved(band.view).0;
        }
        self.grips = std::mem::take(&mut self.grips)
            .into_iter()
            .map(|grip| {
                let rect = match &grip.part {
                    Part::Track(rect) | Part::Before(rect) => *rect,
                    Part::Pages(rects) => rects.first().copied().unwrap_or_default(),
                };
                let by = moved(rect).0;
                Grip::shifted(grip, [0.0, by])
            })
            .collect();
        self.size[1] -= most;
        // A thumb at the side says there is more, and how much.
        let across = px(3.0).max(2.0);
        let x = if frame == Frame::List {
            self.size[0] - across
        } else if one_panel {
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
            let thumb = Identity::Thumb(key.0, part);
            self.push(thumb, rect, Draw::Plate(plate, None));
        }
        self.bands.push(Band {
            key,
            view,
            most,
            at,
            rows,
            over: false,
        });
        self
    }
}

/// What two boxes, left, top, width and height, have in common.
fn shared(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let low = [0, 1].map(|axis| a[axis].max(b[axis]));
    let high = [0, 1].map(|axis| (a[axis] + a[axis + 2]).min(b[axis] + b[axis + 2]));
    [
        low[0],
        low[1],
        (high[0] - low[0]).max(0.0),
        (high[1] - low[1]).max(0.0),
    ]
}
