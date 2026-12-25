//! More lists round the edges of the picture than it has room for: each side and the middle have
//! a part of it to themselves, and what is too long there scrolls.

use crate::frame::ui::Place;

use super::{Across, BETWEEN, Block, PLACES, REDUCED, Scene, Type, across, column, scrolled, seen};

/// The size lists are set at that scroll: small enough to show much, and no hardship to read.
const SIZE: f64 = REDUCED[2];

pub(super) fn share(kind: &mut Type, scene: &Scene<'_>, buttons: &[[f64; 4]]) -> Vec<Block> {
    let unit = scene.canvas.unit * SIZE;
    let [left, top, right, bottom] = scene.canvas.safe();
    let between = (BETWEEN * unit).round();
    let groups = |place: Place| -> Vec<_> {
        scene
            .groups
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, group)| group.place == place && seen(group, scene.theme))
            .collect()
    };
    let lanes: Vec<Vec<_>> = (0..3)
        .map(|at| {
            let down = PLACES.iter().skip(at).step_by(3);
            down.map(|place| (*place, groups(*place)))
                .filter(|(_, groups)| !groups.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|lane: &Vec<_>| !lane.is_empty())
        .collect();
    let count = lanes.len().max(1) as f64;
    let wide = ((right - left - between * (count - 1.0)) / count)
        .max(1.0)
        .floor();
    let mut blocks = Vec::new();
    for (at, lane) in lanes.into_iter().enumerate() {
        let x = left + at as f64 * (wide + between);
        // A thumb's buttons stay free under it.
        let bottom = buttons
            .iter()
            .filter(|button| button[0] < x + wide && x < button[0] + button[2])
            .map(|button| button[1] - between)
            .filter(|above| *above > f64::midpoint(top, bottom))
            .fold(bottom, f64::min);
        let room = (bottom - top).max(1.0);
        let set: Vec<_> = lane
            .iter()
            .map(|(_, groups)| column(kind, scene, groups, unit, [wide, room]))
            .collect();
        let shares = shares(&set, room - between * (set.len() - 1) as f64);
        let mut above = top;
        for (at, ((place, groups), (block, tall))) in
            lane.iter().zip(set.into_iter().zip(&shares)).enumerate()
        {
            let block = if block.size[1] > *tall {
                scrolled(scene, block, groups, unit, *tall)
            } else {
                block
            };
            let [across_it, tall] = block.size;
            let below: f64 = shares[at + 1..].iter().map(|tall| tall + between).sum();
            let own = match PLACES.iter().position(|other| other == place).unwrap_or(0) / 3 {
                0 => top,
                1 => top + (room - tall) / 2.0,
                _ => bottom - tall,
            };
            let y = own.min(bottom - below - tall).max(above).round();
            let x = match across(*place) {
                Across::Left => x,
                Across::Centre => x + ((wide - across_it) / 2.0).round(),
                Across::Right => x + wide - across_it,
            };
            let mut whole = Block::default();
            whole.absorb(block, [x, y]);
            blocks.push(whole);
            above = y + tall + between;
        }
    }
    blocks
}

/// How tall each may be: a short one is whole, and the long ones have what is left alike.
fn shares(blocks: &[Block], room: f64) -> Vec<f64> {
    let mut shares: Vec<f64> = blocks.iter().map(|block| block.size[1]).collect();
    let mut order: Vec<_> = (0..shares.len()).collect();
    order.sort_by(|a, b| shares[*a].total_cmp(&shares[*b]));
    let mut left = room;
    for (done, at) in order.iter().enumerate() {
        let most = (left / (shares.len() - done) as f64).floor().max(1.0);
        shares[*at] = shares[*at].min(most);
        left -= shares[*at];
    }
    shares
}
