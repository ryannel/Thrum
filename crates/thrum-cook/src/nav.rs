//! The nav cook: an assembled level's navigation tiles, built with
//! `thrum-nav` and written into the cooked store beside the game's other
//! products. A level is assembled in code, so the game's own cook step hands
//! it over, and the cook reads no source file.

use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};

use rayon::prelude::*;
use thrum_asset::{Head, nav_tile_name};
use thrum_core::profile::Number;
use thrum_nav::{NavAgent, NavLevel, NavTile, TileBuilder, TileId, level_tiles_within, tile_price};

use crate::{CookError, Cooker};

/// What one nav cook did.
#[derive(Clone, Debug, Default)]
pub struct NavCookReport {
    /// Tiles of every level state and nav agent handed to the cook, by identity.
    pub tiles: usize,
    /// Tiles built and written, because the store did not hold their identity.
    pub built: usize,
    /// The tiles built, by nav agent index, place and identity, in build order.
    pub built_tiles: Vec<(usize, [i32; 2], TileId)>,
    /// Bytes of the tiles built.
    pub bytes: u64,
    /// Time spent working out identities.
    pub price_time: Duration,
    /// Time spent building tiles.
    pub build_time: Duration,
    /// Time spent writing and publishing.
    pub publish_time: Duration,
    /// The new publication, when a tile was written.
    pub published: Option<Head>,
}

/// Cook the navigation tiles of a level, in one or more states (such as a
/// gate open and closed), for each nav agent: every tile of
/// [`thrum_nav::level_tiles_within`] the level's ground. A tile whose identity the
/// store already holds is not built again, so a cook after an edit builds
/// only the tiles the edit reaches. The manifest the cook publishes carries
/// every product already published.
///
/// # Errors
/// I/O failure writing a product or publishing, or a built tile that does
/// not decode from its own stored bytes.
pub fn cook_nav(
    cooker: &mut Cooker,
    levels: &[NavLevel<'_>],
    agents: &[NavAgent],
) -> Result<NavCookReport, CookError> {
    cook_nav_reaching(cooker, levels, agents, Number::ZERO)
}

/// [`cook_nav`], and also every tile within `reach` of the level's ground,
/// in world units: a level built on demand wants the tiles round its points
/// of interest, which may lie past its ground, so a scene cooks out to its
/// navigation radius.
///
/// # Errors
/// As [`cook_nav`].
pub fn cook_nav_reaching(
    cooker: &mut Cooker,
    levels: &[NavLevel<'_>],
    agents: &[NavAgent],
    reach: Number,
) -> Result<NavCookReport, CookError> {
    let mut report = NavCookReport::default();
    let start = Instant::now();
    let mut seen = BTreeSet::new();
    // (level, agent, place, identity) for every tile the store lacks.
    let mut wanted = Vec::new();
    for (level_index, level) in levels.iter().enumerate() {
        for (agent_index, agent) in agents.iter().enumerate() {
            for coord in level_tiles_within(*level, agent, reach) {
                let identity = tile_price(*level, agent, coord).identity;
                if !seen.insert(identity) {
                    continue;
                }
                if !cooker.has_nav_tile(&nav_tile_name(identity.0)) {
                    wanted.push((level_index, agent_index, coord, identity));
                }
            }
        }
    }
    report.tiles = seen.len();
    report.price_time = start.elapsed();
    let start = Instant::now();
    let built: Vec<Result<(String, Vec<u8>), CookError>> = wanted
        .par_iter()
        .map_init(
            TileBuilder::default,
            |builder, &(level, agent, coord, identity)| {
                let agent = &agents[agent];
                let stored = builder
                    .build(levels[level], agent, coord)
                    .to_stored(identity);
                NavTile::from_stored(agent, coord, identity, &stored).map_err(|error| {
                    CookError::Source(format!("nav tile {coord:?} does not decode: {error:?}"))
                })?;
                Ok((nav_tile_name(identity.0), stored))
            },
        )
        .collect();
    let tiles = built.into_iter().collect::<Result<Vec<_>, _>>()?;
    report.build_time = start.elapsed();
    report.built = tiles.len();
    report.bytes = tiles.iter().map(|(_, bytes)| bytes.len() as u64).sum();
    report.built_tiles = wanted
        .iter()
        .map(|&(_, agent, coord, identity)| (agent, coord, identity))
        .collect();
    let start = Instant::now();
    report.published = cooker.publish_nav_tiles(&tiles)?;
    report.publish_time = start.elapsed();
    Ok(report)
}
