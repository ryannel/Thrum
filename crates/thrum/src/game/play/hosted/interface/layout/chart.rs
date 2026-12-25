//! A map: a piece of the world from above, inside a square or a disc.

use thrum_ui::Plate;

use crate::frame::ui::{Chart, Mark, Shows, linear};

use super::{Block, Clip, Column, Draw, Identity, Item, Row, Type, length};

impl Column<'_> {
    pub(super) fn chart(
        &self,
        _kind: &mut Type,
        (element, chart): (usize, &Chart),
        rows: &[Row<'_>],
        room: f64,
    ) -> Block {
        let mut block = Block::default();
        let side = self.px(f64::from(chart.side)).min(room).max(1.0);
        let whole = [0.0, 0.0, side, side];
        let radius = if chart.round {
            length(side / 2.0)
        } else {
            self.corner().min(length(side / 2.0))
        };
        let key = |element, part| Identity::Element(self.group, element, part);
        let [red, green, blue, alpha] = linear(self.theme.panel);
        let ground = Plate {
            radius,
            // What is on it has to read against a bright sky as well.
            fill: [red, green, blue, 1.0 - 0.3 * (1.0 - alpha)],
            ..Plate::default()
        };
        let shadow = Some(self.shadow(12.0, 0.34));
        block.push(key(element, 0), whole, Draw::Plate(ground, shadow));
        let clip = Clip {
            rect: whole,
            radius: radius.into(),
            fade: 0.0,
        };
        let view = View {
            chart,
            scale: side / f64::from(chart.across),
            side,
        };
        for row in rows {
            let Row::Mark(element, mark) = row else {
                continue;
            };
            for (part, (rect, draw)) in self.mark(&view, mark).into_iter().enumerate() {
                let mut item = Item::new(key(*element, part), rect, draw);
                item.clipped(clip);
                block.items.push(item);
            }
        }
        // Its rim lies over what is cut at its edge.
        let edge = linear(self.theme.ink);
        let rim = Plate {
            radius,
            fill: [0.0; 4],
            border: length(self.px(2.0).max(1.0)),
            edge: [edge[0], edge[1], edge[2], 0.38],
            ..Plate::default()
        };
        block.push(key(element, 1), whole, Draw::Plate(rim, None));
        block.size = [side, side];
        block
    }

    fn mark(&self, view: &View<'_>, mark: &Mark) -> Vec<([f64; 4], Draw)> {
        let tint = linear(mark.color);
        let turned = view.chart.turned + mark.turned;
        let mut middle = view.place(mark.at);
        let points = self.px(f64::from(mark.size)).max(2.0);
        let [size, reach] = match mark.shows {
            Shows::Dot => [[points; 2], [points / 2.0; 2]],
            Shows::Picture(picture) => {
                let [across, down] = self.art.size(picture).unwrap_or([1.0; 2]).map(f64::from);
                let scale = points / across.max(down);
                let size = [across * scale, down * scale];
                [size, [points / 2.0; 2]]
            }
            Shows::Area(size, _) => {
                let size = size.map(|side| (f64::from(side) * view.scale).max(1.0));
                [size, [0.0; 2]]
            }
        };
        if mark.kept {
            middle = view.kept(middle, reach[0] + self.px(3.0));
        }
        let mut rect = [
            middle[0] - size[0] / 2.0,
            middle[1] - size[1] / 2.0,
            size[0],
            size[1],
        ];
        if !view.shows(rect) {
            return Vec::new();
        }
        match mark.shows {
            Shows::Dot => {
                let ring = self.px(1.5).max(1.0);
                let plate = |radius: f64, fill| Plate {
                    radius: length(radius),
                    fill,
                    ..Plate::default()
                };
                let under = rect;
                let under = [
                    under[0] - ring,
                    under[1] - ring,
                    under[2] + 2.0 * ring,
                    under[3] + 2.0 * ring,
                ];
                let dark = plate(points / 2.0 + ring, [0.0, 0.004, 0.012, 0.7 * tint[3]]);
                vec![
                    (under, Draw::Plate(dark, None)),
                    (rect, Draw::Plate(plate(points / 2.0, tint), None)),
                ]
            }
            Shows::Picture(asset) | Shows::Area(_, Some(asset)) => {
                vec![(rect, self.fitted(asset, tint, turned))]
            }
            Shows::Area(_, None) => {
                if turned == 0.0 {
                    // Two that touch in the world touch on the map.
                    let end = [rect[0] + rect[2], rect[1] + rect[3]].map(f64::round);
                    let start = [rect[0], rect[1]].map(f64::round);
                    rect = [
                        start[0],
                        start[1],
                        (end[0] - start[0]).max(1.0),
                        (end[1] - start[1]).max(1.0),
                    ];
                }
                let plate = Plate {
                    fill: tint,
                    turned,
                    ..Plate::default()
                };
                vec![(rect, Draw::Plate(plate, None))]
            }
        }
    }
}

/// How the world is laid on a map.
struct View<'a> {
    chart: &'a Chart,
    /// Pixels to a unit of the world.
    scale: f64,
    side: f64,
}

impl View<'_> {
    /// Where a place in the world is, from the map's top left.
    fn place(&self, at: [f32; 2]) -> [f64; 2] {
        let from = [0, 1].map(|axis| f64::from(at[axis]) - f64::from(self.chart.middle[axis]));
        let (sin, cos) = f64::from(self.chart.turned).sin_cos();
        let right = from[0].mul_add(cos, -(from[1] * sin));
        let up = from[0].mul_add(sin, from[1] * cos);
        [
            right.mul_add(self.scale, self.side / 2.0),
            (-up).mul_add(self.scale, self.side / 2.0),
        ]
    }

    /// Whether any of a box can be on the map, however it is turned.
    fn shows(&self, [x, y, wide, high]: [f64; 4]) -> bool {
        let half = self.side / 2.0;
        let away = [x + wide / 2.0 - half, y + high / 2.0 - half];
        let reach = wide.hypot(high) / 2.0;
        if self.chart.round {
            away[0].hypot(away[1]) < half + reach
        } else {
            away.iter().all(|side| side.abs() < half + reach)
        }
    }

    /// The place on the way there from the middle that is still this far inside the edge.
    fn kept(&self, at: [f64; 2], inside: f64) -> [f64; 2] {
        let half = self.side / 2.0;
        let room = (half - inside).max(0.0);
        let from = at.map(|side| side - half);
        let far = if self.chart.round {
            from[0].hypot(from[1])
        } else {
            from[0].abs().max(from[1].abs())
        };
        let share = if far > room { room / far } else { 1.0 };
        from.map(|side| side.mul_add(share, half))
    }
}
