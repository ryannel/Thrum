//! What stands over things in the world: laid out when what it says changes, and moved each picture.

use std::collections::HashMap;

use crate::frame::ui::{Group, Seen, Thing, key_id};

use super::{
    art::Art,
    layout::{self, Canvas, Held, Item, Scene, Type},
    paint::List,
};

struct Label {
    says: Group,
    held: Vec<Held>,
    items: Vec<Item>,
    size: [f64; 2],
    rows: usize,
    used: bool,
}

/// Where one label is in this picture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stand {
    key: u64,
    /// Which of the labels it was described as.
    index: usize,
    at: [f64; 2],
    depth: f32,
    alpha: f32,
}

#[derive(Default)]
pub(super) struct Labels {
    kept: HashMap<u64, Label>,
    /// The nearest first.
    stands: Vec<Stand>,
    canvas: Option<Canvas>,
    /// How many were laid out, over the run.
    pub(super) laid: u64,
}

impl Labels {
    pub(super) fn clear(&mut self) {
        self.kept.clear();
        self.stands.clear();
    }

    /// Lay out the labels that say something new, and find where all of them are. `scene` has only
    /// labels in it. Whether anything is to be drawn anew.
    pub(super) fn place(&mut self, kind: &mut Type, scene: &Scene<'_>) -> bool {
        if self.canvas != Some(scene.canvas) {
            self.canvas = Some(scene.canvas);
            self.kept.clear();
        }
        let mut anew = false;
        let mut stands = Vec::with_capacity(scene.groups.len());
        let mut held = scene.held;
        for (index, group) in scene.groups.iter().enumerate() {
            let Some(over) = &group.over else { continue };
            let own;
            (own, held) = held.split_at(layout::controls(group).min(held.len()));
            let key = match over.thing {
                Thing::Entity(entity) => key_id((entity.0, group.at[0].to_bits())),
                _ => key_id(("place", index)),
            };
            let known = self.kept.get_mut(&key);
            let known = known.filter(|label| {
                !label.used && label.held == own && label.says.elements == group.elements
            });
            let size = if let Some(label) = known {
                label.used = true;
                label.size
            } else {
                // Two over one thing are told apart by their order.
                let key = match self.kept.get(&key) {
                    Some(label) if label.used => key_id((key, index)),
                    _ => key,
                };
                let (items, size) = layout::label(kind, scene, index);
                self.laid += 1;
                anew = true;
                let label = Label {
                    says: (*group).clone(),
                    held: own.to_vec(),
                    rows: items.iter().map(|item| item.draw.rows()).sum(),
                    items,
                    size,
                    used: true,
                };
                self.kept.insert(key, label);
                stands.push(stand(
                    (key, index),
                    scene.canvas,
                    over.seen,
                    (size, over.kept),
                ));
                continue;
            };
            stands.push(stand(
                (key, index),
                scene.canvas,
                over.seen,
                (size, over.kept),
            ));
        }
        self.kept.retain(|_, label| std::mem::take(&mut label.used));
        stands.sort_by(|a, b| a.depth.total_cmp(&b.depth));
        self.thin(&mut stands);
        anew |= stands != self.stands;
        self.stands = stands;
        anew
    }

    /// Two names over one another read as neither, so the farther goes faint where a nearer one
    /// covers it: the more of it, the fainter.
    fn thin(&self, stands: &mut [Stand]) {
        let boxed = |stand: &Stand| {
            let size = self
                .kept
                .get(&stand.key)
                .map_or([0.0; 2], |label| label.size);
            let at = stand.at;
            [at[0], at[1], at[0] + size[0], at[1] + size[1]]
        };
        let boxes: Vec<_> = stands.iter().map(boxed).collect();
        for (at, stand) in stands.iter_mut().enumerate().skip(1) {
            let [left, top, right, bottom] = boxes[at];
            let area = ((right - left) * (bottom - top)).max(1.0);
            let covered = boxes[..at].iter().fold(0.0, |most: f64, near| {
                let across = right.min(near[2]) - left.max(near[0]);
                let down = bottom.min(near[3]) - top.max(near[1]);
                most.max(across.max(0.0) * down.max(0.0) / area)
            });
            #[expect(clippy::cast_possible_truncation, reason = "a share of a box")]
            let covered = covered as f32;
            stand.alpha *= 1.0 - 0.85 * (covered / 0.35).min(1.0);
        }
    }

    /// Draw them, the farthest first, and only the nearest where there are more rows than these.
    pub(super) fn draw(&self, rows: &mut List, art: &Art, most: usize) {
        let mut left = most;
        let near = self.stands.iter().take_while(|stand| {
            let rows = self.kept.get(&stand.key).map_or(0, |label| label.rows);
            let fits = rows <= left;
            left = left.saturating_sub(rows);
            fits
        });
        let near = near.count();
        for stand in self.stands[..near].iter().rev() {
            if let Some(label) = self.kept.get(&stand.key) {
                #[cfg(feature = "dev")]
                rows.label.replace(stand.index);
                for item in &label.items {
                    rows.moved(item, art, stand.at, stand.alpha);
                }
            }
        }
        #[cfg(feature = "dev")]
        rows.label.take();
    }

    /// What can be pressed on them, the farthest first, where it is in this picture.
    pub(super) fn pressed(&self) -> impl Iterator<Item = (&Item, [f64; 2])> {
        self.stands.iter().rev().flat_map(|stand| {
            let items = self.kept.get(&stand.key).map(|label| &label.items);
            let items = items.into_iter().flatten();
            items
                .filter(|item| matches!(item.draw, layout::Draw::Button { .. }))
                .map(|item| (item, stand.at))
        })
    }

    /// What one of them is made of, and where it is in this picture.
    pub(super) fn of(&self, index: usize) -> Option<(&[Item], [f64; 2])> {
        let stand = self.stands.iter().find(|stand| stand.index == index)?;
        let label = self.kept.get(&stand.key)?;
        Some((&label.items, stand.at))
    }

    /// Each label's top left and size, for a report.
    pub(super) fn stands(&self) -> impl Iterator<Item = ([f64; 2], [f64; 2])> {
        self.stands.iter().filter_map(|stand| {
            let label = self.kept.get(&stand.key)?;
            Some((stand.at, label.size))
        })
    }
}

/// A label stands on its place with the middle of its foot.
fn stand(
    (key, index): (u64, usize),
    canvas: Canvas,
    seen: Seen,
    (size, kept): ([f64; 2], bool),
) -> Stand {
    let place = [0, 1].map(|axis| f64::from(seen.at[axis]) * canvas.extent[axis]);
    let mut at = [place[0] - size[0] / 2.0, place[1] - size[1]];
    if kept {
        let [left, top, right, bottom] = canvas.safe();
        let most = [right - size[0], bottom - size[1]];
        at = [
            at[0].clamp(left, most[0].max(left)),
            at[1].clamp(top, most[1].max(top)),
        ];
    }
    Stand {
        key,
        index,
        at: at.map(f64::round),
        depth: seen.depth,
        alpha: seen.alpha,
    }
}

#[cfg(all(test, feature = "dev"))]
mod tests {
    use super::Labels;

    impl Labels {
        /// How clear one of them is in this picture.
        pub(in super::super) fn clear_of(&self, index: usize) -> Option<f32> {
            let mut stands = self.stands.iter();
            let stand = stands.find(|stand| stand.index == index)?;
            Some(stand.alpha)
        }
    }
}
