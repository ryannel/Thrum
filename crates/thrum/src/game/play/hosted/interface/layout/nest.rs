//! Boxes inside one another: how much room each asks for, what it gives up where there is less, and
//! where things stand in it.

use crate::frame::ui::{Align, Kind, Nest, Panel, key_id, linear};

use super::{
    Backing, Block, Column, Identity, Row, Type, Works,
    scroll::{Frame, Hold},
};

/// The space between two things in a row, a grid or a list that says none, in points.
const GAP: f64 = 8.0;

/// What a box has to work with: its own column, its space, and its padding across and down.
struct Inside<'a> {
    column: Column<'a>,
    gap: Option<f64>,
    padding: [f64; 2],
}

impl<'a> Column<'a> {
    fn within(&self, nest: &Nest) -> Inside<'a> {
        let padded = match nest.kind {
            Kind::Tile => true,
            _ => !matches!(nest.panel, None | Some(Panel::None)),
        };
        let points = f64::from(self.theme.padding);
        let padding = if matches!(nest.kind, Kind::Tile) {
            [self.px(points * 0.8); 2]
        } else if padded {
            [self.px(points), self.px(points * 0.7)]
        } else {
            [0.0; 2]
        };
        let align = match nest.kind {
            Kind::Tile | Kind::Grid(_) => Align::Center,
            _ => self.texts,
        };
        Inside {
            column: Column {
                align: nest.align.unwrap_or(align),
                bare: self.bare && !padded,
                nested: true,
                stretch: 0.0,
                framed: None,
                ..*self
            },
            gap: nest.gap.map(|points| self.px(f64::from(points))),
            padding,
        }
    }

    /// The width a box asks for.
    pub(super) fn nest_natural(
        &self,
        kind: &mut Type,
        nest: &Nest,
        rows: &[Row<'_>],
        most: f64,
    ) -> f64 {
        if let Some(points) = nest.size[0] {
            return self.px(f64::from(points)).min(most);
        }
        let Inside {
            column,
            gap,
            padding,
        } = self.within(nest);
        let around = 2.0 * padding[0];
        let most = (most - around).max(1.0);
        let each = gap.unwrap_or_else(|| self.px(GAP));
        let widest = |kind: &mut Type| {
            let rows = rows.iter();
            rows.map(|row| column.natural(kind, row, most))
                .fold(0.0, f64::max)
        };
        around
            + match nest.kind {
                Kind::Map(chart) => self.px(f64::from(chart.side)),
                Kind::Column | Kind::List(_) | Kind::Tile => widest(kind),
                Kind::Grid(across) => {
                    let count = rows.len().clamp(1, across.into()) as f64;
                    let cell = widest(kind).ceil();
                    // Its cells get smaller before it has fewer beside one another.
                    let least = rows.iter().map(|row| column.least(row, cell).ceil());
                    let least = least.fold(1.0, f64::max);
                    let count = (((most + each) / (least + each)).floor()).clamp(1.0, count);
                    (count * (cell + each) - each).min(most)
                }
                Kind::Row => {
                    let solid = rows.iter().filter(|row| !matches!(row, Row::Space));
                    let widths: Vec<_> = solid
                        .map(|row| column.natural(kind, row, most).ceil())
                        .collect();
                    let between = each * widths.len().saturating_sub(1) as f64;
                    let whole = widths.iter().sum::<f64>() + between;
                    whole.min(most)
                }
            }
    }

    /// The least width something is still worth looking at in, in a row that is too long.
    fn least(&self, row: &Row<'_>, natural: f64) -> f64 {
        natural.min(match row {
            Row::Text(..) => self.px(64.0),
            Row::Bar(..) => self.px(36.0),
            Row::Control(control, _) => match control.works {
                Works::Slot(_) => self.px(38.0),
                Works::Press => natural,
                _ => self.px(180.0),
            },
            Row::Nest(_, nest, rows) => match nest.kind {
                Kind::Row => natural,
                // A grid keeps its columns, and what is beside it goes under it instead.
                Kind::Grid(across) => {
                    let cells = rows.iter().map(|row| self.least(row, self.px(120.0)));
                    let across = f64::from(across).min(rows.len() as f64);
                    let gap = nest.gap.map_or(GAP, f64::from);
                    let cell = cells.fold(1.0, f64::max) + self.px(gap);
                    cell.mul_add(across, 2.0 * self.within(nest).padding[0])
                }
                _ => self.px(120.0),
            },
            Row::Space | Row::Mark(..) => 0.0,
            Row::Picture(..) | Row::Prompts(_) => natural,
        })
    }

    pub(super) fn nest(
        &self,
        kind: &mut Type,
        (element, nest): (usize, &Nest),
        rows: &[Row<'_>],
        width: f64,
    ) -> Block {
        let wanted = self.nest_natural(kind, nest, rows, width);
        // What has room left over in it takes all there is, and so do tiles under one another.
        let spread = match nest.kind {
            Kind::Row => rows.iter().any(|row| matches!(row, Row::Space)),
            Kind::Tile => true,
            _ => false,
        };
        let outer = if spread && nest.size[0].is_none() {
            width
        } else {
            wanted.ceil().min(width)
        };
        let Inside {
            mut column,
            gap,
            padding,
        } = self.within(nest);
        let room = (outer - 2.0 * padding[0]).max(1.0);
        let least = nest.size[1].map_or(0.0, |points| self.px(f64::from(points)));
        let least = (least.max(self.stretch) - 2.0 * padding[1]).max(0.0);
        let key = |part| Identity::Element(self.group, element, part);
        let mut inside = match nest.kind {
            Kind::Map(chart) => {
                let mut map = self.chart(kind, (element, &chart), rows, room);
                map.drawn(nest.motion.grown.into(), nest.motion.alpha);
                self.moved(&mut map, nest);
                return map;
            }
            Kind::Row => column.beside(kind, rows, [room, least], gap),
            Kind::Grid(across) => column.cells(kind, rows, (room, across), gap),
            Kind::Column => column.under(kind, rows, [room, least], gap),
            Kind::List(tall) => {
                let gap = gap.unwrap_or_else(|| self.px(GAP));
                let tall = self.px(f64::from(tall));
                let mut list = column.under(kind, rows, [room, least], Some(gap));
                if list.size[1] > tall {
                    // The thumb stands beside what scrolls.
                    let aside = self.px(12.0);
                    list = column.under(kind, rows, [(room - aside).max(1.0), least], Some(gap));
                    list.size[0] = room;
                    let key = (self.place, key_id((self.head, element)));
                    let at = self.scrolled.get(&key).copied().unwrap_or(0.0);
                    list = list.scroll(&Hold {
                        key,
                        tall,
                        at,
                        unit: self.unit,
                        ink: linear(self.theme.ink),
                        frame: Frame::List,
                    });
                }
                list
            }
            Kind::Tile => {
                let Some((Row::Control(control, held), rows)) = rows.split_first() else {
                    return Block::default();
                };
                let tones = self.tones(control.enabled, *held);
                column.ink = Some(tones.text);
                let inside = column.under(kind, rows, [room, least], gap);
                let mut whole = Block::default();
                let size = [outer, inside.size[1] + 2.0 * padding[1]];
                self.plate(&mut whole, control, (&tones, *held), size);
                let spare = (room - inside.size[0]).max(0.0) / 2.0;
                whole.absorb(inside, [padding[0] + spare.round(), padding[1]]);
                whole.size = size;
                self.press_in(&mut whole, *held);
                whole.drawn(nest.motion.grown.into(), nest.motion.alpha);
                self.moved(&mut whole, nest);
                return whole;
            }
        };
        if inside.items.is_empty() && nest.size == [None; 2] {
            // A name that is not there yet has no panel either.
            return Block::default();
        }
        inside.size[1] = inside.size[1].max(least);
        let size = [outer, inside.size[1] + 2.0 * padding[1]];
        let mut whole = Block::default();
        let backing = match nest.panel {
            None | Some(Panel::None) => None,
            Some(Panel::Theme) => {
                let (tint, skin) = self.theme.ground();
                Some(Backing { tint, skin })
            }
            Some(Panel::Color(color)) => Some(Backing {
                tint: linear(color),
                skin: None,
            }),
            Some(Panel::Skin(skin)) => Some(Backing {
                tint: [1.0; 4],
                skin: Some(skin),
            }),
        };
        if let Some(backing) = backing.filter(|backing| backing.tint[3] > 0.0) {
            let draw = self.backing(backing, size, false);
            whole.push(key(0), [0.0, 0.0, size[0], size[1]], draw);
        }
        whole.absorb(inside, padding);
        whole.size = size;
        whole.drawn(nest.motion.grown.into(), nest.motion.alpha);
        self.moved(&mut whole, nest);
        whole
    }

    /// Draw it aside of where it stands.
    fn moved(&self, block: &mut Block, nest: &Nest) {
        let by = nest
            .motion
            .offset
            .map(|points| (f64::from(points) * self.unit).round());
        for item in &mut block.items {
            for (axis, by) in by.into_iter().enumerate() {
                item.shown.shift[axis] += by;
                if let Some(clip) = &mut item.shown.clip {
                    clip.rect[axis] += by;
                }
            }
        }
    }

    /// Set rows under one another in this width, and in at least this height.
    fn under(
        &self,
        kind: &mut Type,
        rows: &[Row<'_>],
        [width, least]: [f64; 2],
        gap: Option<f64>,
    ) -> Block {
        let blocks: Vec<_> = rows.iter().map(|row| self.row(kind, row, width)).collect();
        let apart = |at: usize| match (at.checked_sub(1).map(|at| &rows[at]), &rows[at]) {
            (None | Some(Row::Space), _) | (_, Row::Space) => 0.0,
            (Some(before), after) => gap.unwrap_or_else(|| self.gap(before, after)),
        };
        let tall: f64 = blocks.iter().map(|block| block.size[1]).sum::<f64>()
            + (0..rows.len()).map(apart).sum::<f64>();
        let spaces = rows.iter().filter(|row| matches!(row, Row::Space)).count();
        let spare = (least - tall).max(0.0);
        let mut whole = Block::default();
        // With nothing to push things apart, they stand in the middle of a box that is taller.
        let mut y = if spaces == 0 && self.stretch > 0.0 {
            (spare / 2.0).round()
        } else {
            0.0
        };
        for (at, block) in blocks.into_iter().enumerate() {
            y += apart(at);
            let tall = block.size[1];
            whole.absorb(block, [0.0, y]);
            y += tall;
            if matches!(rows[at], Row::Space) {
                y += (spare / spaces as f64).floor();
            }
        }
        whole.size = [width, y.max(least)];
        whole
    }

    /// Set rows side by side on one middle line, and in more lines where even the least of each is
    /// too much for one.
    fn beside(
        &self,
        kind: &mut Type,
        rows: &[Row<'_>],
        [width, least]: [f64; 2],
        gap: Option<f64>,
    ) -> Block {
        let gap = gap.unwrap_or_else(|| self.px(GAP));
        let asked: Vec<_> = rows
            .iter()
            .map(|row| {
                let natural = self.natural(kind, row, width).ceil();
                (row, natural, self.least(row, natural).ceil())
            })
            .collect();
        let mut lines: Vec<Vec<(&Row<'_>, f64, f64)>> = Vec::new();
        let mut taken = 0.0;
        for one in asked {
            let step = if matches!(one.0, Row::Space) {
                0.0
            } else {
                one.2 + gap
            };
            match lines.last_mut() {
                Some(line) if taken + step - gap <= width => line.push(one),
                _ => {
                    lines.push(vec![one]);
                    taken = 0.0;
                }
            }
            taken += step;
        }
        if lines.len() > 1 {
            // Unlike things as many to a line may be wider than the box, and then each line keeps
            // what fitted in it.
            let fits = |line: &Vec<(&Row<'_>, f64, f64)>| {
                let solid = line.iter().filter(|one| !matches!(one.0, Row::Space));
                solid.map(|one| one.2 + gap).sum::<f64>() - gap <= width
            };
            let evened = even(&lines);
            if evened.iter().all(fits) {
                lines = evened;
            }
        }
        let mut whole = Block::default();
        let mut y = 0.0;
        for (at, line) in lines.iter().enumerate() {
            if at > 0 {
                y += gap;
            }
            let least = if lines.len() == 1 { least } else { 0.0 };
            let set = self.line(kind, line, [width, least], gap);
            let [wide, tall] = set.size;
            whole.absorb(set, [self.aside(width - wide), y]);
            y += tall;
        }
        whole.size = [width, y];
        whole
    }

    fn line(
        &self,
        kind: &mut Type,
        line: &[(&Row<'_>, f64, f64)],
        [width, least]: [f64; 2],
        gap: f64,
    ) -> Block {
        let space = |row: &Row<'_>| matches!(row, Row::Space);
        let solid = line.iter().filter(|(row, ..)| !space(row));
        let between = gap * solid.clone().count().saturating_sub(1) as f64;
        let room = (width - between).max(1.0);
        let [natural, small] = solid.fold([0.0; 2], |[natural, small], (_, wide, least)| {
            [natural + wide, small + least]
        });
        // Each gives up a like part of what it can.
        let kept = if natural > room {
            ((room - small) / (natural - small).max(1.0)).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let widths: Vec<_> = line
            .iter()
            .map(|(_, natural, least)| (natural - least).mul_add(kept, *least).floor())
            .collect();
        let mut blocks: Vec<_> = line
            .iter()
            .zip(&widths)
            .map(|((row, ..), wide)| self.row(kind, row, *wide))
            .collect();
        let tall = blocks
            .iter()
            .map(|block| block.size[1])
            .fold(least, f64::max);
        for (block, ((row, ..), wide)) in blocks.iter_mut().zip(line.iter().zip(&widths)) {
            self.stretched(kind, block, (row, *wide), tall);
        }
        let taken = widths.iter().sum::<f64>() + between;
        let spaces = line.iter().filter(|(row, ..)| space(row)).count();
        let spare = (width - taken).max(0.0) / spaces.max(1) as f64;
        let mut whole = Block::default();
        let mut x = 0.0;
        let mut first = true;
        for (block, ((row, ..), wide)) in blocks.into_iter().zip(line.iter().zip(&widths)) {
            if space(row) {
                x += spare.floor();
                continue;
            }
            if !std::mem::take(&mut first) {
                x += gap;
            }
            let down = ((tall - block.size[1]) / 2.0).round();
            whole.absorb(block, [x, down]);
            x += wide;
        }
        whole.size = [x, tall];
        whole
    }

    /// Have a tile or a panel be as tall as the tallest of those beside it.
    fn stretched(
        &self,
        kind: &mut Type,
        block: &mut Block,
        (row, wide): (&Row<'_>, f64),
        tall: f64,
    ) {
        if let Row::Nest(_, nest, _) = row
            && (nest.kind == Kind::Tile || nest.panel.is_some())
            && block.size[1] < tall
        {
            let column = Self {
                stretch: tall,
                ..*self
            };
            *block = column.row(kind, row, wide);
        }
    }

    /// Set rows in cells of one size, as many across as asked or as there is room for.
    fn cells(
        &self,
        kind: &mut Type,
        rows: &[Row<'_>],
        (width, across): (f64, u16),
        gap: Option<f64>,
    ) -> Block {
        let gap = gap.unwrap_or_else(|| self.px(GAP));
        let [mut natural, mut least] = [1.0_f64; 2];
        for row in rows {
            let asked = self.natural(kind, row, width).ceil();
            natural = natural.max(asked);
            least = least.max(self.least(row, asked).ceil());
        }
        let fits = |cell: f64| ((width + gap) / (cell + gap)).floor().max(1.0);
        let count = fits(least).min(across.into());
        let cell = natural.min(((width + gap) / count - gap).floor()).max(1.0);
        let mut blocks: Vec<_> = rows.iter().map(|row| self.row(kind, row, cell)).collect();
        let tall = blocks.iter().map(|block| block.size[1]).fold(0.0, f64::max);
        for (block, row) in blocks.iter_mut().zip(rows) {
            self.stretched(kind, block, (row, cell), tall);
        }
        let mut whole = Block::default();
        let shown = count.min(rows.len() as f64);
        let start = self.aside((width - (shown * (cell + gap) - gap)).max(0.0));
        let lines = (rows.len() as f64 / count).ceil();
        for (at, block) in blocks.into_iter().enumerate() {
            let down = (at as f64 / count).floor();
            let over = at as f64 - down * count;
            let middle = ((tall - block.size[1]) / 2.0).round();
            let at = [
                over.mul_add(cell + gap, start),
                down.mul_add(tall + gap, middle),
            ];
            whole.absorb(block, at);
        }
        whole.size = [width, (lines * (tall + gap) - gap).max(0.0)];
        whole
    }
}

/// The same things in as many lines with as many in each, so that ten slots break into five and five.
fn even<T: Copy>(lines: &[Vec<T>]) -> Vec<Vec<T>> {
    let all: Vec<T> = lines.iter().flatten().copied().collect();
    let each = all.len().div_ceil(lines.len());
    all.chunks(each).map(<[T]>::to_vec).collect()
}
