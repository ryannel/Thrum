//! The cell-size comparison: for each fraction of the radius and each nav
//! agent, which named cases the mesh gets right, and the cells and time of one
//! tile of the trek.

use std::time::Instant;

use serde_json::{Value, json};
use thrum_nav::{NavLevel, NavMesh, TileBuilder};

use thrum_core::profile::Number;
use thrum_nav::NavAgent;
use thrum_sim3d::{FixedLevel, PieceBuilder};

use thrum_nav_fixtures::levels::{agents, judge, mesh_of, n, named_ground, ratio, solid, trek, v};

/// The narrowest gap in a wall across a lane that the mesh passes, as a
/// multiple of the body's width, in twentieths from one to three; the worse of
/// a gap centred on a cell edge and one centred off the grid.
fn narrowest_gap(agent: NavAgent) -> Option<f64> {
    (20..=60).find_map(|twentieths| {
        let open = [Number::ZERO, ratio(37, 100)].into_iter().all(|centre| {
            let half = agent.radius * ratio(twentieths, 20);
            let mut b = PieceBuilder::default();
            let wall = [n(6), ratio(31, 5)];
            let pieces = vec![
                solid(
                    &mut b,
                    v(ratio(-1, 2), ratio(-1, 2), n(-3)),
                    v(ratio(25, 2), Number::ZERO, n(3)),
                ),
                solid(
                    &mut b,
                    v(wall[0], Number::ZERO, n(-3)),
                    v(wall[1], n(3), centre - half),
                ),
                solid(
                    &mut b,
                    v(wall[0], Number::ZERO, centre + half),
                    v(wall[1], n(3), n(3)),
                ),
            ];
            let level = FixedLevel::assemble(&pieces);
            let mesh =
                NavMesh::build_whole(NavLevel::new(&level), agent, &mut TileBuilder::default());
            mesh.reachable(
                v(n(1), Number::ZERO, centre),
                v(n(11), Number::ZERO, centre),
            )
        });
        open.then(|| f64::from(twentieths) / 20.0)
    })
}

/// Builds of the timed tile; the median is reported.
const REPEATS: usize = 15;

/// One row per fraction and nav agent, as JSON.
///
/// # Panics
/// Panics on a cell count that is not positive.
pub fn cells(divisions: &[i32]) -> Value {
    let level = trek();
    let nav = NavLevel::new(&level);
    let mut rows = Vec::new();
    for &division in divisions {
        for (name, base) in agents() {
            let agent = base
                .with_cell_divisions(division)
                .expect("a positive cell count");
            let mut builder = TileBuilder::default();
            let mut right = Vec::new();
            let mut wrong = Vec::new();
            for case in named_ground(&base) {
                let mesh = mesh_of(&case, agent, &mut builder);
                if judge(&case, &mesh) {
                    right.push(case.name);
                } else {
                    wrong.push(case.name);
                }
            }
            // The trek's busiest tile: the one with the most solid cells.
            let mesh = NavMesh::build_whole(nav, agent, &mut builder);
            let (coord, counts) = mesh
                .tiles()
                .map(|tile| (tile.coord, builder.build_counted(nav, &agent, tile.coord).1))
                .max_by_key(|(coord, counts)| (counts.cells, [-coord[0], -coord[1]]))
                .expect("the trek has tiles");
            let mut times = Vec::with_capacity(REPEATS);
            for _ in 0..REPEATS {
                let start = Instant::now();
                let tile = builder.build(nav, &agent, coord);
                times.push(start.elapsed().as_secs_f64() * 1e3);
                assert_eq!(tile.coord, coord);
            }
            times.sort_by(f64::total_cmp);
            let cell = agent.cell_size();
            rows.push(json!({
                "fraction": format!("1/{division}"),
                "divisions": division,
                "agent": name,
                "radius": f32::from_bits(base.radius.to_bits()),
                "cell_size": f32::from_bits(cell.to_bits()),
                "tile_size": f32::from_bits(agent.tile_size().to_bits()),
                "named_right": right,
                "named_wrong": wrong,
                "narrowest_gap_body_widths": narrowest_gap(agent),
                "tile": coord,
                "tile_cells": counts.cells,
                "tile_open_spans": counts.open_spans,
                "tile_primitives": counts.primitives,
                "tiles_in_trek": mesh.tiles().count(),
                "tile_ms_median": times[REPEATS / 2],
                "tile_ms_min": times[0],
                "tile_ms_per_square_metre": times[REPEATS / 2] / f64::from(f32::from_bits(agent.tile_size().to_bits())).powi(2),
            }));
        }
    }
    Value::Array(rows)
}
