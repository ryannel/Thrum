//! Where the water a level holds stands, how it moves, and the ground cut to hold it.
//!
//! Everything here is `+ - * /` and square roots in `f64`, which give the same bits on every
//! machine, so that a level compiled in a browser is the level compiled on a Mac.

use std::{cmp::Reverse, collections::BinaryHeap};

use super::{
    Terrain,
    water::{GroundPoint, Kind, Water},
};
use crate::{Error, Num};

/// How far a lake stands below its brim, and a dug one below the ground around it.
const FREEBOARD: f64 = 0.3;
/// The least a river falls, over the distance it runs.
const LEAST_FALL: f64 = 1.0 / 500.0;
/// The most it may fall, averaged over its width.
const MOST_FALL: f64 = 1.0 / 8.0;
/// The most it may cut through a hill, and the most its bed may be raised over a dip at the end.
const MOST_CUT: f64 = 6.0;
const MOST_RAISED: f64 = 1.0;
/// The most half cells a river's points may lead over, on the terrain and off it.
const LONGEST: f64 = 2_097_152.0;
/// How steeply banks rise from the water, over the distance.
const BANK: f64 = 0.5;
/// The fastest a river runs, in metres a second.
const MOST_SPEED: f64 = 4.0;
/// The part of a river's speed with which its edges push towards the middle, so that nothing that
/// floats is left on a bank.
const GATHER: f64 = 0.12;
/// How far a river runs on under what it meets, in its widths. In a lake with room for it the current
/// fades over a longer way and spreads as it goes, so that what it brings is not left in one place.
const RUN_ON: f64 = 2.5;
const RUN_INTO_LAKE: f64 = 8.0;
/// How much the current in a lake widens on either side, over the distance.
const SPREAD: f64 = 0.15;

/// What the survey found of one piece of water, in recipe order.
#[derive(Clone, Debug)]
#[cfg_attr(
    not(feature = "dev"),
    expect(dead_code, reason = "only an inspection of the level reads it")
)]
pub(super) enum Report {
    Lake {
        brim: f64,
        level: f64,
        area: f64,
        deepest: f64,
    },
    /// At each point it was given that lies on it: level, slope and speed in the middle.
    River {
        points: Vec<(GroundPoint, [f64; 3])>,
    },
}

impl Report {
    /// The water as the level's inspection lists it, in metres and metres a second.
    #[cfg(feature = "dev")]
    pub(super) fn read(&self) -> serde_json::Value {
        let near = |value: f64| (value * 1000.0).round() / 1000.0;
        match self {
            Self::Lake {
                brim,
                level,
                area,
                deepest,
            } => serde_json::json!({"lake": {
                "height": near(*level), "brim": near(*brim), "deepest": near(*deepest),
                "square metres": area.round(),
            }}),
            Self::River { points } => {
                let points: Vec<_> = points
                    .iter()
                    .map(|(place, [level, slope, speed])| {
                        serde_json::json!({
                            "at": place.metres().map(near), "height": near(*level),
                            "slope": (slope * 1e5).round() / 1e5, "speed": near(*speed),
                        })
                    })
                    .collect();
                serde_json::json!({"river": points})
            }
        }
    }
}

/// The ground and the water at every height of the terrain, with x varying fastest.
pub(super) struct Survey {
    pub(super) width: usize,
    pub(super) depth: usize,
    pub(super) cell: f64,
    origin: [f64; 2],
    pub(super) ground: Vec<f64>,
    pub(super) level: Vec<Option<f64>>,
    /// The surface that a river's bank stands beside, where it falls from height to height.
    pub(super) bank: Vec<Option<f64>>,
    pub(super) flow: Vec<[f64; 2]>,
    /// The slope of the surface, which is what makes white water.
    pub(super) slope: Vec<f64>,
    /// The most metres of open water the wind has.
    pub(super) breadth: f64,
    pub(super) reports: Vec<Report>,
}

impl Survey {
    pub(super) fn of<'w>(
        terrain: &Terrain,
        waters: impl Iterator<Item = &'w Water> + Clone,
    ) -> Result<Self, Error> {
        let (width, depth) = terrain.size();
        let origin = terrain.origin();
        let count = width * depth;
        let mut survey = Self {
            width,
            depth,
            cell: metres(terrain.cell()),
            origin: [origin.x, origin.z].map(metres),
            ground: terrain
                .heights()
                .iter()
                .map(|height| metres(Num(*height)))
                .collect(),
            level: vec![None; count],
            bank: vec![None; count],
            flow: vec![[0.0; 2]; count],
            slope: vec![0.0; count],
            breadth: 0.0,
            reports: Vec::new(),
        };
        let mut rims = Vec::new();
        for water in waters.clone() {
            if let Kind::Lake { at, dug, .. } = &water.kind {
                let rim = dug
                    .map(|(radius, depth)| survey.dig(at.metres(), metres(radius), metres(depth)));
                rims.push(rim);
            }
        }
        let mut lakes = Vec::new();
        let mut rims = rims.into_iter();
        for water in waters.clone() {
            if let Kind::Lake { at, height, .. } = &water.kind {
                let height = height.map(metres);
                let rim = rims.next().flatten();
                let lake = survey
                    .fill(at.metres(), height, rim)
                    .map_err(|reason| water.refused(reason))?;
                lakes.push(lake);
            }
        }
        let mut lakes = lakes.into_iter();
        for water in waters {
            let report = match &water.kind {
                Kind::Lake { .. } => lakes.next().expect("every lake was filled"),
                Kind::River {
                    along,
                    width,
                    depth,
                } => survey
                    .run(along, metres(*width), metres(*depth))
                    .map_err(|reason| water.refused(reason))?,
            };
            survey.reports.push(report);
        }
        Ok(survey)
    }

    fn place(&self, index: usize) -> [f64; 2] {
        [
            self.origin[0] + (index % self.width) as f64 * self.cell,
            self.origin[1] + (index / self.width) as f64 * self.cell,
        ]
    }

    /// The nearest height to a place, or none past the terrain's edge.
    fn nearest(&self, [x, z]: [f64; 2]) -> Option<usize> {
        let column = ((x - self.origin[0]) / self.cell + 0.5).floor();
        let row = ((z - self.origin[1]) / self.cell + 0.5).floor();
        (column >= 0.0 && row >= 0.0 && column < self.width as f64 && row < self.depth as f64)
            .then(|| whole(row) * self.width + whole(column))
    }

    /// The heights that share a triangle's edge with one.
    pub(super) fn beside(&self, index: usize) -> impl Iterator<Item = usize> + use<> {
        const EDGES: &[(isize, isize)] = &[(-1, 0), (1, 0), (0, -1), (0, 1), (1, 1), (-1, -1)];
        self.at_steps(index, EDGES)
    }

    /// The heights that share a cell with one.
    pub(super) fn around_one(&self, index: usize) -> impl Iterator<Item = usize> + use<> {
        const CORNERS: &[(isize, isize)] = &[(1, -1), (-1, 1)];
        self.beside(index).chain(self.at_steps(index, CORNERS))
    }

    fn at_steps(
        &self,
        index: usize,
        steps: &'static [(isize, isize)],
    ) -> impl Iterator<Item = usize> + use<> {
        let (width, depth) = (self.width, self.depth);
        let (x, z) = (index % width, index / width);
        steps.iter().filter_map(move |&(dx, dz)| {
            let x = x.checked_add_signed(dx).filter(|x| *x < width)?;
            let z = z.checked_add_signed(dz).filter(|z| *z < depth)?;
            Some(z * width + x)
        })
    }

    fn edge(&self, index: usize) -> bool {
        let (x, z) = (index % self.width, index / self.width);
        x == 0 || z == 0 || x + 1 == self.width || z + 1 == self.depth
    }

    /// The heights within a distance of a place.
    fn around(&self, at: [f64; 2], reach: f64) -> impl Iterator<Item = usize> + use<> {
        let span = |axis: usize, count: usize| {
            let from = (at[axis] - reach - self.origin[axis]) / self.cell;
            let to = (at[axis] + reach - self.origin[axis]) / self.cell;
            whole(from.max(0.0))..whole((to + 1.0).max(0.0)).min(count)
        };
        let (width, columns) = (self.width, span(0, self.width));
        span(1, self.depth)
            .flat_map(move |row| columns.clone().map(move |column| row * width + column))
    }

    /// Dig a bowl and give the height of the lowest ground around it.
    fn dig(&mut self, at: [f64; 2], radius: f64, depth: f64) -> f64 {
        let shape = Shore::new(at, radius);
        let beyond = 2.0 * self.cell.max(radius / 16.0);
        let mut rim = f64::INFINITY;
        for index in self.around(at, radius + beyond) {
            let (far, shore) = shape.at(self.place(index));
            if far >= shore && far <= shore + 1.5 * self.cell {
                rim = rim.min(self.ground[index]);
            }
        }
        if !rim.is_finite() {
            // The whole bowl is smaller than a cell, or lies beyond the terrain.
            return self.nearest(at).map_or(0.0, |index| self.ground[index]);
        }
        let highest = self.ground.iter().copied().fold(rim, f64::max);
        // The ground is one even beach from the rim to well under the water, so that the waterline
        // crosses every cell where the shore does, and no cell's corners show in it.
        let beach = (3.0 * self.cell).min(radius / 2.0);
        let fall = (2.0 * FREEBOARD / beach).min(depth / radius);
        for index in self.around(at, radius + (highest - rim) / BANK + self.cell) {
            let (far, shore) = shape.at(self.place(index));
            let most = if far < shore {
                let inward = shore - far;
                let under = eased((inward - beach) / (shore - beach));
                rim - fall * inward - (depth - fall * shore) * under
            } else {
                rim + (far - shore) * BANK
            };
            self.ground[index] = self.ground[index].min(most);
        }
        rim
    }

    /// Fill the hollow around a place.
    fn fill(
        &mut self,
        at: [f64; 2],
        height: Option<f64>,
        rim: Option<f64>,
    ) -> Result<Report, String> {
        let start = self
            .nearest(at)
            .ok_or("it lies outside the level's terrain")?;
        // Search outward, always through the lowest open height, until the terrain's edge.
        let mut open = BinaryHeap::from([(Reverse(Metres(self.ground[start])), Reverse(start))]);
        let mut seen = vec![false; self.ground.len()];
        seen[start] = true;
        // What is reached before the brim is in the hollow. What is reached after it is beyond.
        let (mut brim, mut lowest, mut inside) = (f64::NEG_INFINITY, start, start);
        while let Some((Reverse(Metres(ground)), Reverse(index))) = open.pop() {
            if ground > brim {
                brim = ground;
                inside = lowest;
            }
            if ground < self.ground[lowest] {
                lowest = index;
            }
            if self.edge(index) {
                break;
            }
            for next in self.beside(index) {
                if !std::mem::replace(&mut seen[next], true) {
                    open.push((Reverse(Metres(self.ground[next])), Reverse(next)));
                }
            }
        }
        let lowest = inside;
        let bottom = self.ground[lowest];
        let level = height.unwrap_or_else(|| rim.unwrap_or(brim).min(brim) - FREEBOARD);
        if level <= bottom {
            return Err(if height.is_some() {
                format!("the ground there is no lower than {bottom:.2} m, and the lake {level:.2}")
            } else if let Some(rim) = rim {
                format!(
                    "at the heights of this terrain, {:.2} m apart, its hollow is {:.2} m deep, and \
                     the water stands {FREEBOARD} m under the ground around it",
                    self.cell,
                    (rim - bottom).max(0.0)
                )
            } else {
                format!(
                    "the ground there has no hollow to fill: water would run off at {brim:.2} m, \
                     and the lowest ground is {bottom:.2}"
                )
            });
        }
        if level >= brim {
            let most = (brim * 100.0).floor() / 100.0 - 0.01;
            return Err(format!(
                "at {level:.2} m it would run over: the most .height that holds is {most:.2}"
            ));
        }
        let mut wet = vec![lowest];
        let mut next = 0;
        let mut inside = vec![false; self.ground.len()];
        inside[lowest] = true;
        while let Some(&index) = wet.get(next) {
            next += 1;
            if self.level[index].is_some() {
                let [x, z] = self.place(index);
                return Err(format!(
                    "it runs into another lake near ({x:.0}, {z:.0}): pour one lake, or keep them apart"
                ));
            }
            for beside in self.beside(index) {
                if self.ground[beside] < level && !std::mem::replace(&mut inside[beside], true) {
                    wet.push(beside);
                }
            }
        }
        let area = wet.len() as f64 * self.cell * self.cell;
        for index in wet {
            self.level[index] = Some(level);
        }
        self.breadth = self.breadth.max(area.sqrt());
        Ok(Report::Lake {
            brim,
            level,
            area,
            deepest: level - bottom,
        })
    }

    /// The height of the ground at a place, from the triangle it is on.
    fn ground_at(&self, [x, z]: [f64; 2]) -> f64 {
        let along = |at: f64, origin: f64, count: usize| {
            let cells = ((at - origin) / self.cell).max(0.0).min((count - 1) as f64);
            let first = whole(cells).min(count - 2);
            (first, cells - first as f64)
        };
        let (column, u) = along(x, self.origin[0], self.width);
        let (row, v) = along(z, self.origin[1], self.depth);
        let low = row * self.width + column;
        let corners = [low, low + 1, low + self.width, low + self.width + 1];
        blend(corners.map(|index| self.ground[index]), u, v)
    }

    /// Cut the bed of a river and let it run.
    fn run(&mut self, along: &[GroundPoint], width: f64, depth: f64) -> Result<Report, String> {
        if width < 4.0 * self.cell {
            return Err(format!(
                "it is {width:.1} m wide, and on a terrain of {:.1} m cells a river takes {:.1}",
                self.cell,
                4.0 * self.cell
            ));
        }
        let across = (self.width.min(self.depth) - 1) as f64 * self.cell;
        if width > across {
            return Err(format!(
                "it is {width:.0} m wide, and the terrain is {across:.0} across"
            ));
        }
        let course = self.course(along, width)?;
        let samples = self.profile(&course, width, depth)?;
        // A point off the terrain, or deep in the lake that the river starts in, is not on it.
        let points = along
            .iter()
            .filter_map(|&place| {
                let far = |sample: &&Sample| Metres(length(sample.at, place.metres()));
                let near = samples.iter().min_by_key(far)?;
                (far(&near).0 <= width).then_some((place, [near.level, near.slope, near.speed]))
            })
            .collect();
        self.cut(&samples, width, depth);
        self.breadth = self.breadth.max(width);
        Ok(Report::River { points })
    }

    /// Follow a river's points from where its water starts to where it ends.
    fn course(&self, along: &[GroundPoint], width: f64) -> Result<Course, String> {
        let step = self.cell / 2.0;
        let most = LONGEST * step;
        let long: f64 = along
            .windows(2)
            .map(|pair| length(pair[0].metres(), pair[1].metres()))
            .sum();
        if long > most {
            return Err(format!(
                "it is {long:.0} m long, and over cells of {:.2} m {most:.0} is the most",
                self.cell
            ));
        }
        let mut line = curve(along, step);
        if line.len() < 2 {
            return Err("its points are all in one place".to_owned());
        }
        let far = [
            self.origin[0] + (self.width - 1) as f64 * self.cell,
            self.origin[1] + (self.depth - 1) as f64 * self.cell,
        ];
        // How far a place lies inside the terrain's edge.
        let inside = |[x, z]: [f64; 2]| {
            (x - self.origin[0])
                .min(far[0] - x)
                .min(z - self.origin[1])
                .min(far[1] - z)
        };
        if !line.iter().any(|at| inside(*at) >= 0.0) {
            return Err("it lies outside the level's terrain".to_owned());
        }
        // A river given to just short of the edge runs on over it, at either end.
        let leaves = |line: &mut Vec<[f64; 2]>| {
            let end = line[line.len() - 1];
            if inside(end) > 2.0 * width {
                return false;
            }
            let before = line[line.len() - 2];
            let towards = [(end[0] - before[0]), (end[1] - before[1])];
            let steps = whole(8.0 * width / step);
            let on = |count: usize| [0, 1].map(|axis| end[axis] + towards[axis] * count as f64);
            let Some(out) = (0..steps).find(|count| inside(on(*count)) < -width) else {
                return false;
            };
            line.extend((1..=out).map(on));
            true
        };
        line.reverse();
        let enters = leaves(&mut line);
        line.reverse();
        let first = line
            .iter()
            .position(|at| inside(*at) >= -width)
            .unwrap_or(0);
        line.drain(..first);
        let water = |at: [f64; 2]| self.nearest(at).and_then(|index| self.level[index]);
        // Where it starts in other water, its own surface begins where it leaves that, and what is
        // before the last of it is not the river's.
        let run_on = whole(RUN_ON * width / step);
        let wet = line.iter().take_while(|at| water(**at).is_some()).count();
        if wet == line.len() {
            return Err("all of it lies in water that is there already".to_owned());
        }
        line.drain(..wet.saturating_sub(run_on));
        let wet = wet.min(run_on);
        let source = match wet {
            0 if enters => Source::Edge,
            0 => Source::Spring,
            _ => Source::Water {
                level: water(line[wet - 1]).expect("the sample is wet"),
                until: wet - 1,
            },
        };
        let mouth = (wet..line.len()).find(|index| water(line[*index]).is_some());
        if let Some(mouth) = mouth
            && wet > 0
            && mouth < wet + 2 * whole(width / step)
        {
            return Err("it leaves water and meets it again within two of its widths".to_owned());
        }
        let mut fades = RUN_ON * width;
        let end = if let Some(mouth) = mouth {
            // The line may graze a shore on its way in. Where it comes out again it would be lost.
            let shore = whole(width / step);
            let wet = |index: &usize| line.get(*index).is_some_and(|at| water(*at).is_some());
            let out = (mouth..line.len())
                .find(|&index| !wet(&index) && !(index..index + shore).any(|ahead| wet(&ahead)));
            if let Some(out) = out {
                let [[x, z], [on_x, on_z]] = [line[mouth], line[out]];
                return Err(format!(
                    "it runs into other water near ({x:.0}, {z:.0}) and out of it near ({on_x:.0}, \
                     {on_z:.0}): end it in that water, and pour a second river on from there"
                ));
            }
            // It runs on for a while under the surface of what it meets.
            let level = water(line[mouth]).expect("the sample is wet");
            let last = line[line.len() - 1];
            let on = [0, 1].map(|axis| last[axis] - line[line.len() - 2][axis]);
            let most = mouth + whole(RUN_INTO_LAKE * width / step);
            for count in 1..=(most + 1).saturating_sub(line.len()) {
                line.push([0, 1].map(|axis| last[axis] + on[axis] * count as f64));
            }
            let still = |at: [f64; 2]| {
                self.nearest(at).is_some_and(|index| {
                    self.level[index].is_some() && self.flow[index].iter().all(|flow| *flow == 0.0)
                })
            };
            // The far shore is well beyond where it ends.
            let open = (mouth..most)
                .take_while(|index| still(line[*index]))
                .count();
            let run_on = whole(0.6 * open as f64).max(run_on);
            fades = run_on as f64 * step;
            line.truncate(mouth + run_on + 1);
            End::Water { level, from: mouth }
        } else {
            let entered = line.iter().position(|at| inside(*at) >= 0.0).unwrap_or(0);
            let out = |line: &[[f64; 2]]| {
                (entered..line.len()).find(|index| inside(line[*index]) < -width)
            };
            let gone = match out(&line) {
                Some(gone) => Some(gone),
                None if leaves(&mut line) => out(&line),
                None => None,
            };
            let Some(gone) = gone else {
                let [x, z] = line[line.len() - 1];
                return Err(format!(
                    "it ends on dry land at ({x:.0}, {z:.0}): take it into a lake, into a river \
                     poured before it, or to the terrain's edge"
                ));
            };
            if let Some([x, z]) = line[gone..].iter().find(|at| inside(**at) >= 0.0) {
                return Err(format!(
                    "it runs off the terrain and back onto it near ({x:.0}, {z:.0}): pour a second \
                     river from there"
                ));
            }
            line.truncate(gone + 1);
            End::Edge
        };
        let apart = whole(3.0 * width / step);
        let stride = whole(width / (4.0 * step)).max(1);
        for (index, a) in line.iter().enumerate().step_by(stride) {
            for b in line.iter().skip(index + apart).step_by(stride) {
                let (dx, dz) = (a[0] - b[0], a[1] - b[1]);
                if dx * dx + dz * dz < width * width {
                    return Err(format!(
                        "it runs into itself near ({:.0}, {:.0})",
                        b[0], b[1]
                    ));
                }
            }
        }
        Ok(Course {
            line,
            step,
            source,
            end,
            fades,
        })
    }

    /// The level, slope and speed of a river at each sample of its course.
    fn profile(&self, course: &Course, width: f64, depth: f64) -> Result<Vec<Sample>, String> {
        let Course { line, step, .. } = course;
        let step = *step;
        let count = line.len();
        let half = whole(width / step).max(1);
        let ground: Vec<f64> = line.iter().map(|at| self.ground_at(*at)).collect();
        // Every surface so far is the lowest ground so far, and falls all the way.
        let mut level = Vec::with_capacity(count);
        let (held, mut last) = match course.source {
            Source::Water { level, until } => (until + half, level),
            _ => (0, f64::INFINITY),
        };
        for (index, ground) in ground.iter().enumerate() {
            if index > held || held == 0 {
                last = (last - LEAST_FALL * step).min(ground - depth / 4.0);
            }
            level.push(last);
        }
        let end = match course.end {
            End::Water { from, .. } => from,
            End::Edge => count - 1,
        };
        level.truncate(end + 1);
        let mut level = smoothed(&level, half);
        if let Source::Water { level: lake, .. } = course.source {
            for level in level.iter_mut().take(held + 1) {
                *level = lake;
            }
            for index in held + 1..level.len() {
                level[index] = level[index].min(level[index - 1]);
            }
        }
        if let End::Water { level: lake, .. } = course.end {
            for (index, level) in level.iter_mut().enumerate() {
                let most = lake + (end - index) as f64 * step * LEAST_FALL;
                let raised = most - *level;
                let [x, z] = line[index];
                if matches!(course.source, Source::Water { .. }) && index <= held && raised > 0.0 {
                    return Err(format!(
                        "it would run uphill: it leaves water at {level:.2} m and ends in water at \
                         {lake:.2}"
                    ));
                }
                if raised > 0.0 && most > ground[index] + MOST_RAISED {
                    return Err(format!(
                        "it would run uphill: at ({x:.0}, {z:.0}) the ground is {:.1} m below the \
                         water it ends in, which stands at {lake:.2}",
                        lake - ground[index]
                    ));
                }
                *level = level.max(most);
            }
        }
        for index in 0..level.len() {
            let [x, z] = line[index];
            let cut = ground[index] - level[index];
            if cut > MOST_CUT + depth / 4.0 {
                return Err(format!(
                    "at ({x:.0}, {z:.0}) it must cut {cut:.1} m through a hill, and {MOST_CUT:.0} \
                     is the most"
                ));
            }
            let to = (index + half).min(level.len() - 1);
            let run = (to - index) as f64 * step;
            let fall = level[index] - level[to];
            if to >= index + half && fall > run * MOST_FALL {
                return Err(format!(
                    "at ({x:.0}, {z:.0}) it falls {fall:.1} m in {run:.0}, and 1 in 8 is the most"
                ));
            }
        }
        let fall: Vec<f64> = (0..level.len())
            .map(|index| {
                let (from, to) = (index.saturating_sub(1), (index + 1).min(level.len() - 1));
                (level[from] - level[to]) / ((to - from) as f64 * step)
            })
            .collect();
        let slope = smoothed(&fall, half);
        let pace = 25.0 * cube_root(depth * depth);
        let bend = self.bends(line, step, width);
        let seed = hash(line[0][0].to_bits() ^ line[0][1].to_bits().rotate_left(17));
        let samples = line.iter().enumerate().map(|(index, &at)| {
            let along = index as f64 * step;
            let last = index.min(end);
            let slope = slope[last].max(LEAST_FALL);
            // A spring starts narrow, and comes to its width over two of them.
            let grown = match course.source {
                Source::Spring => 0.55 + 0.45 * eased(along / (2.0 * width)),
                _ => 1.0,
            };
            let past = (index - last) as f64 * step;
            let begun = match course.source {
                Source::Water { until, .. } => eased((index + 1) as f64 / (until + 1) as f64),
                _ => 1.0,
            };
            let ended = match course.end {
                End::Water { .. } => 1.0 - eased(past / course.fades),
                End::Edge => 1.0,
            };
            let bank = |side: u64| {
                let wander = noise(seed ^ side, along / (1.4 * width));
                width / 2.0 * grown * (1.0 - 0.18 * wander)
            };
            Sample {
                at,
                level: level[last],
                slope,
                speed: (pace * slope.sqrt()).min(MOST_SPEED),
                bend: bend[index],
                banks: [bank(1), bank(2)],
                deep: grown,
                past,
                spread: match course.end {
                    End::Water { .. } if course.fades > RUN_ON * width => {
                        1.0 + 2.0 * SPREAD * past / width
                    }
                    _ => 1.0,
                },
                fade: begun * ended,
            }
        });
        Ok(samples.collect())
    }

    /// Where the deepest line runs across a river, from -0.5 to 0.5 of its half width, for each
    /// sample. It is on the outside of a bend.
    #[expect(clippy::unused_self, reason = "one step of the survey")]
    fn bends(&self, line: &[[f64; 2]], step: f64, width: f64) -> Vec<f64> {
        let heading = |index: usize| {
            let (from, to) = (index.saturating_sub(1), (index + 1).min(line.len() - 1));
            unit([line[to][0] - line[from][0], line[to][1] - line[from][1]])
        };
        let turn: Vec<f64> = (0..line.len())
            .map(|index| {
                let next = (index + 1).min(line.len() - 1);
                let (a, b) = (heading(index), heading(next));
                (a[0] * b[1] - a[1] * b[0]) / step
            })
            .collect();
        smoothed(&turn, whole(width / step).max(1))
            .into_iter()
            // The outside of a bend is away from where the river turns.
            .map(|turn| (-turn * width * 1.5).clamp(-0.5, 0.5))
            .collect()
    }

    /// Shape the ground beside a river and set its water on it.
    fn cut(&mut self, samples: &[Sample], width: f64, depth: f64) {
        let crest = 2.5 * self.cell;
        let highest = self
            .ground
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max);
        let lowest = self.ground.iter().copied().fold(f64::INFINITY, f64::min);
        // For each height, how far along the course the nearest of it is, and how far from it.
        let mut near = vec![(f64::INFINITY, 0.0); self.ground.len()];
        for (index, pair) in samples.windows(2).enumerate() {
            let [a, b] = [pair[0].at, pair[1].at];
            let up = (highest - pair[0].level).max(0.0) / BANK;
            let down = (pair[0].level + FREEBOARD - lowest).max(0.0) * 3.0;
            let reach =
                width / 2.0 * pair[0].spread + crest + up.max(down).min(2.0 * MOST_CUT / BANK);
            let along = [b[0] - a[0], b[1] - a[1]];
            let square = along[0] * along[0] + along[1] * along[1];
            for at in self.around(a, reach) {
                let [x, z] = self.place(at);
                let from = [x - a[0], z - a[1]];
                let part = ((from[0] * along[0] + from[1] * along[1]) / square).clamp(0.0, 1.0);
                let off = [from[0] - along[0] * part, from[1] - along[1] * part];
                let far = off[0] * off[0] + off[1] * off[1];
                if far < near[at].0 {
                    near[at] = (far, index as f64 + part);
                }
            }
        }
        for (index, (far, along)) in near.into_iter().enumerate() {
            if !far.is_finite() {
                continue;
            }
            let first = whole(along).min(samples.len() - 2);
            let part = along - first as f64;
            let (a, b) = (&samples[first], &samples[first + 1]);
            let mix = |a: f64, b: f64| a + (b - a) * part;
            let place = self.place(index);
            let towards = unit([b.at[0] - a.at[0], b.at[1] - a.at[1]]);
            let from = [place[0] - a.at[0], place[1] - a.at[1]];
            let right = towards[0] * from[1] - towards[1] * from[0];
            let side = usize::from(right > 0.0);
            let held = self.level[index].is_some();
            let spread = if held { mix(a.spread, b.spread) } else { 1.0 };
            let bank = mix(a.banks[side], b.banks[side]) * spread;
            let far = far.sqrt();
            let past = mix(a.past, b.past);
            let level = mix(a.level, b.level);
            let bend = mix(a.bend, b.bend);
            // Across the river from -1 at one bank to 1 at the other.
            let across = if right > 0.0 { far / bank } else { -far / bank };
            let off = if across > bend {
                (across - bend) / (1.0 - bend)
            } else {
                (across - bend) / (1.0 + bend)
            };
            // Beyond 1 this is negative, and is no longer the river.
            let full = 1.0 - off * off;
            let shaped = past < width;
            if held {
                if full > 0.0 && shaped {
                    let deep = depth * full * (1.0 - past / width) * mix(a.fade, b.fade);
                    self.ground[index] = self.ground[index].min(level - deep);
                }
            } else if !shaped {
                continue;
            } else if far < bank {
                self.ground[index] = level - depth * full * mix(a.deep, b.deep);
                self.level[index] = Some(level);
                self.slope[index] = mix(a.slope, b.slope);
            } else {
                let out = far - bank;
                if out < crest {
                    self.bank[index] = Some(level);
                }
                let most = level + out * BANK;
                let least = if out < crest {
                    level + (out * BANK).min(FREEBOARD)
                } else {
                    level + FREEBOARD - (out - crest) / 3.0
                };
                self.ground[index] = self.ground[index].max(least).min(most);
            }
            // The edges push inward, on the last of the bank too, so that nothing strands.
            if (held && full <= 0.0) || far >= bank + 1.5 * self.cell {
                continue;
            }
            let speed = mix(a.speed, b.speed) * mix(a.fade, b.fade) / spread;
            let along = speed * full.max(0.0) * if held { 1.0 } else { mix(a.deep, b.deep) };
            // In the open lake there is no bank to be left on, and the current moves outward by what
            // it spreads.
            let open = held
                && spread > 1.0
                && !self
                    .around_one(index)
                    .any(|beside| self.level[beside].is_none());
            let gather = if open {
                -along * (b.spread - a.spread) / length(a.at, b.at) / spread * far
            } else {
                speed * GATHER * ((off.abs() - 0.5) * 2.0).clamp(0.0, 1.0)
            };
            let inward = if right > 0.0 { -gather } else { gather };
            // Rightwards of a heading in x and z is a quarter turn of it.
            let flow = [
                towards[0] * along - towards[1] * inward,
                towards[1] * along + towards[0] * inward,
            ];
            if held {
                for (axis, flow) in flow.into_iter().enumerate() {
                    self.flow[index][axis] += flow;
                }
            } else {
                self.flow[index] = flow;
            }
        }
    }
}

struct Course {
    /// A place every half cell.
    line: Vec<[f64; 2]>,
    step: f64,
    source: Source,
    end: End,
    /// How far past the water it meets its current ends, in metres.
    fades: f64,
}

#[derive(Clone, Copy)]
enum Source {
    Spring,
    Edge,
    /// Standing water at a level, up to and including a sample.
    Water {
        level: f64,
        until: usize,
    },
}

#[derive(Clone, Copy)]
enum End {
    Edge,
    /// Standing or running water from this sample on, with its level there.
    Water {
        level: f64,
        from: usize,
    },
}

struct Sample {
    at: [f64; 2],
    level: f64,
    slope: f64,
    speed: f64,
    /// Where the deepest line is, in half widths to the right.
    bend: f64,
    /// The way to the left bank and to the right one.
    banks: [f64; 2],
    /// The part of the river's depth and speed it has here.
    deep: f64,
    /// How far this is past where the river met other water.
    past: f64,
    /// How much wider the current is there than the river.
    spread: f64,
    /// The part of its current it has where it is under other water.
    fade: f64,
}

/// The shore of a dug lake: a circle that wanders inwards, the same way for the same place.
struct Shore {
    at: [f64; 2],
    radius: f64,
    lobes: [f64; 6],
}

impl Shore {
    fn new(at: [f64; 2], radius: f64) -> Self {
        let mut seed = hash(at[0].to_bits() ^ at[1].to_bits().rotate_left(23));
        let lobes = [0.055, 0.055, 0.045, 0.045, 0.025, 0.025].map(|most| {
            seed = hash(seed);
            most * (2.0 * part(seed) - 1.0)
        });
        Self { at, radius, lobes }
    }

    /// How far a place is from the middle, and how far the shore is in that direction.
    fn at(&self, [x, z]: [f64; 2]) -> (f64, f64) {
        let (x, z) = (x - self.at[0], z - self.at[1]);
        let far = (x * x + z * z).sqrt();
        if far == 0.0 {
            return (0.0, self.radius);
        }
        // Whole turns of the direction, from its own cosine and sine.
        let (c, s) = (x / far, z / far);
        let twice = [c * c - s * s, 2.0 * c * s];
        let thrice = [twice[0] * c - twice[1] * s, twice[1] * c + twice[0] * s];
        let five = [
            twice[0] * thrice[0] - twice[1] * thrice[1],
            twice[1] * thrice[0] + twice[0] * thrice[1],
        ];
        let turns = [twice, thrice, five];
        let most: f64 = self.lobes.iter().map(|lobe| lobe.abs()).sum();
        let lobes: f64 = turns
            .iter()
            .flatten()
            .zip(self.lobes)
            .map(|(turn, lobe)| turn * lobe)
            .sum();
        (far, self.radius * (1.0 - most + lobes))
    }
}

/// A curve through every point, as places a step apart.
fn curve(along: &[GroundPoint], step: f64) -> Vec<[f64; 2]> {
    let mut points: Vec<[f64; 2]> = along.iter().map(|place| place.metres()).collect();
    points.dedup();
    let [Some(&first), Some(&last)] = [points.first(), points.last()] else {
        return Vec::new();
    };
    if points.len() < 2 {
        return points;
    }
    let beyond = |end: [f64; 2], next: [f64; 2]| [0, 1].map(|axis| 2.0 * end[axis] - next[axis]);
    points.insert(0, beyond(first, points[1]));
    points.push(beyond(last, points[points.len() - 2]));
    let mut fine = vec![first];
    for four in points.windows(4) {
        // Knots by the root of the distance keep a curve through uneven points free of loops.
        let mut knots = [0.0; 4];
        for index in 1..4 {
            knots[index] = knots[index - 1] + length(four[index - 1], four[index]).sqrt();
        }
        let steps = whole(4.0 * length(four[1], four[2]) / step).max(4);
        for index in 1..=steps {
            let t = knots[1] + (knots[2] - knots[1]) * index as f64 / steps as f64;
            let between = |a: [f64; 2], b: [f64; 2], from: f64, to: f64| {
                let part = (t - from) / (to - from);
                [0, 1].map(|axis| a[axis] + (b[axis] - a[axis]) * part)
            };
            let [a, b, c] =
                [0, 1, 2].map(|at| between(four[at], four[at + 1], knots[at], knots[at + 1]));
            let d = between(a, b, knots[0], knots[2]);
            let e = between(b, c, knots[1], knots[3]);
            fine.push(between(d, e, knots[1], knots[2]));
        }
    }
    let mut even = vec![first];
    let mut wait = step;
    for pair in fine.windows(2) {
        let long = length(pair[0], pair[1]);
        let mut from = 0.0;
        while long - from >= wait {
            from += wait;
            wait = step;
            even.push(
                [0, 1].map(|axis| pair[0][axis] + (pair[1][axis] - pair[0][axis]) * from / long),
            );
        }
        wait -= long - from;
    }
    even
}

/// Each value averaged with its neighbours, as many on one side as on the other. What falls all
/// the way still does.
fn smoothed(values: &[f64], half: usize) -> Vec<f64> {
    let mut sums = Vec::with_capacity(values.len() + 1);
    let mut sum = 0.0;
    sums.push(0.0);
    for value in values {
        sum += value;
        sums.push(sum);
    }
    (0..values.len())
        .map(|index| {
            let half = half.min(index).min(values.len() - 1 - index);
            (sums[index + half + 1] - sums[index - half]) / (2 * half + 1) as f64
        })
        .collect()
}

/// Between four corners, by the two triangles that share the edge from the first to the last.
fn blend([a, b, c, d]: [f64; 4], u: f64, v: f64) -> f64 {
    if u >= v {
        a + (b - a) * u + (d - b) * v
    } else {
        a + (c - a) * v + (d - c) * u
    }
}

fn metres(of: Num) -> f64 {
    f64::from(of.float())
}

fn length(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (x, z) = (b[0] - a[0], b[1] - a[1]);
    (x * x + z * z).sqrt()
}

fn unit(of: [f64; 2]) -> [f64; 2] {
    let long = length([0.0; 2], of);
    if long == 0.0 {
        [1.0, 0.0]
    } else {
        of.map(|axis| axis / long)
    }
}

/// From 0 to 1, starting and stopping gently.
fn eased(part: f64) -> f64 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// Newton's steps, because a library's own cube root may differ in its last bit.
fn cube_root(of: f64) -> f64 {
    let mut root = if of > 1.0 { of } else { 1.0 };
    for _ in 0..40 {
        let next = (2.0 * root + of / (root * root)) / 3.0;
        if next.to_bits() == root.to_bits() {
            break;
        }
        root = next;
    }
    root
}

fn hash(seed: u64) -> u64 {
    let mixed = seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}

/// A number from 0 to 1 out of a hash.
fn part(hash: u64) -> f64 {
    (hash >> 32) as f64 / f64::from(u32::MAX)
}

/// A line that wanders between 0 and 1, once in every unit.
fn noise(seed: u64, at: f64) -> f64 {
    let first = whole(at) as u64;
    let [a, b] = [first, first + 1].map(|knot| part(hash(seed.wrapping_add(hash(knot)))));
    a + (b - a) * eased(at - first as f64)
}

/// The whole part of a length that is not negative.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "every caller's number is within a terrain and not negative"
)]
const fn whole(value: f64) -> usize {
    value as usize
}

#[derive(PartialEq)]
struct Metres(f64);
impl Eq for Metres {}
impl PartialOrd for Metres {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Metres {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}
