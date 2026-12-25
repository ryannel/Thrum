//! Put a rebuilt game into the running window: its rules, frame functions and looks take over
//! between two pictures, on the device and surface that are open.

use std::{cell::RefCell, num::NonZeroU32, time::Duration};

use thrum_app::GameError;
use thrum_core::{ClockConfig, TickClock};
use thrum_render::{
    runtime::{FrameError, FrameHost},
    solid::Solid,
};

use super::{
    super::super::assets::Assets, super::hosted_assets::AssetReader, Source, World, content,
    drawn3d, extraction::Retained, outdoors, picture, rejected, scene_lighting, shape_sprite_scene,
};
#[cfg(feature = "ui")]
use super::{SceneState, interface};
use crate::TestGame;

#[expect(
    clippy::print_stderr,
    reason = "report live code reload diagnostics and setting clamps to the tool output"
)]
pub(super) fn apply_pending(host: &mut FrameHost<World, Source>) -> Result<(), GameError> {
    let pending = {
        let mut game = host.source().game.borrow_mut();
        game.dev_link
            .as_mut()
            .and_then(|link| link.pending_code_reload.take())
    };
    let Some(req) = pending else {
        return Ok(());
    };
    let mut loaded_by = serde_json::Value::Null;
    let result = (|| -> crate::Result<(TestGame, Assets, crate::game::reload::ReloadOutcome)> {
        let handoff = {
            let mut game = host.source().game.borrow_mut();
            game.take_code_handoff()?
        };
        let loaded =
            super::super::mac::host_dylib::load_game_library(std::path::Path::new(&req.library))?;
        loaded_by = serde_json::json!({"way": loaded.way, "reason": loaded.reason, "ms": loaded.milliseconds});
        let new_game = loaded.game;
        new_game.verify_dev_rules(&req.pass)?;
        let rules_module = new_game.description.rules_module.ok_or_else(|| {
            crate::Error::invalid("code reload", "rebuilt game has no rules module")
        })?;
        let assets = Assets::load(rules_module)?;
        let (mut new_test_game, outcome) =
            content::start(&host.source().game.borrow_mut(), new_game, handoff)?;
        if new_test_game.is_3d() != host.source().solids.is_some() {
            return Err(crate::Error::refused(
                "T0216",
                "code reload",
                "the game changed between a Camera2d and a Camera3d, and its window is prepared for the other",
                "Stop the game and start it again.",
            ));
        }
        content::ready(
            &mut new_test_game,
            &host.source().game.borrow_mut(),
            &assets,
        )?;
        Ok((new_test_game, assets, outcome))
    })();
    match result {
        Err(error) => {
            content::reply(host.source(), req.id, Err(error));
            Ok(())
        }
        Ok((new_test_game, mut new_assets, outcome)) => {
            new_assets.shaders.retain(|name, _| {
                new_test_game
                    .views
                    .iter()
                    .any(|view| view.shader.is_some_and(|asset| asset.0 == name))
            });
            if let Some(diagnostic) = &outcome.diagnostic {
                eprintln!("code reload: {diagnostic}");
            }
            if let Some(warning) = &outcome.restart_warning {
                eprintln!("{warning}");
            }
            let clamp_lines: Vec<String> = outcome
                .setting_clamps
                .iter()
                .map(crate::game::reload::SettingClamp::diagnostic)
                .collect();
            for line in &clamp_lines {
                eprintln!("{line}");
            }
            let new_rate = new_test_game.authority.program.rate();
            let new_paused = new_test_game.authority.state.paused();
            let new_tick = new_test_game.committed_tick();
            install_program(host, new_test_game, new_assets, outcome.kept_world)?;
            {
                let world = host.world_mut();
                let settings = ClockConfig {
                    tick_hz: NonZeroU32::new(new_rate).expect("validated tick rate"),
                    max_queued_ticks: NonZeroU32::new(32).expect("nonzero queue"),
                    max_ticks_per_call: NonZeroU32::new(32).expect("nonzero callback limit"),
                };
                if let Ok(mut clock) = TickClock::new(settings, Duration::ZERO) {
                    if new_paused {
                        clock.pause();
                    }
                    world.clock = clock;
                }
                if let Some(entry) = &mut world.scene_entry {
                    entry.publish(&world.game.borrow_mut());
                }
            }
            let mut report = content::report(&outcome, new_tick);
            report["loaded_by"] = loaded_by;
            content::reply(host.source(), req.id, Ok(report));
            Ok(())
        }
    }
}

pub(super) fn install_program(
    host: &mut FrameHost<World, Source>,
    new_test_game: TestGame,
    new_assets: Assets,
    kept_world: bool,
) -> Result<(), GameError> {
    let new_capacity = u32::try_from(new_test_game.runtime.read().capacity()).unwrap_or(u32::MAX);
    #[cfg(feature = "ui")]
    let new_has_interface = new_assets.has_pictures()
        || new_test_game
            .frames
            .iter()
            .flatten()
            .any(|frame| frame.uses_ui)
        || new_test_game.has_touch_bindings();
    #[cfg(feature = "ui")]
    let same_interface =
        new_has_interface == (host.source().interface.is_some() && !host.source().bare);
    #[cfg(not(feature = "ui"))]
    let same_interface = true;

    let source = host.source();
    if kept_world
        && same_interface
        && source.assets.pending_shader.is_none()
        && source.assets.catalog.matches_prepared(&new_assets)
        && source.solids.as_ref().is_none_or(|solids| {
            solids.holds_levels_of(&new_test_game)
                && solids.holds_lands_of(&new_test_game)
                && solids.draws(&new_test_game)
        })
        && source.drawn3d.is_some() == drawn3d::used(&new_test_game)
        && source.outdoors.as_ref().map_or_else(
            || source.solids.is_none() || !new_test_game.has_weather(),
            |outdoors| outdoors.draws(&new_test_game),
        )
        && u32::try_from(source.game.borrow_mut().runtime.read().capacity()) == Ok(new_capacity)
        && new_test_game.max_particle_capacity() <= source.game.borrow_mut().max_particle_capacity()
    {
        content::install(host, new_test_game, Some(new_assets));
        return Ok(());
    }

    #[cfg(feature = "ui")]
    let new_interface_display =
        interface::Display::for_reload(Some(&new_test_game.theme), host.source().interface_output)?
            .map(SceneState::new);
    #[cfg(feature = "ui")]
    let new_interface_config = new_interface_display
        .as_ref()
        .map(|_| interface::Display::config());
    #[cfg(not(feature = "ui"))]
    let new_interface_config = None;
    let cooked: Option<thrum_asset_gpu::CookedSource> = new_assets.store.clone().map(Into::into);
    let soils = cooked.clone();
    let sprite_capacity = if new_assets.frames.is_empty() {
        0
    } else {
        new_capacity
    };
    let frame_capacity = new_capacity
        .saturating_add(2048)
        .saturating_add(new_test_game.max_particle_capacity());
    let tile_capacity = if new_assets.tiles.values().any(|tiles| !tiles.is_empty()) {
        frame_capacity
    } else {
        0
    };
    let mut scene = shape_sprite_scene(frame_capacity);
    scene.set_lighting(scene_lighting(&new_test_game.views));
    scene.world_capacity = new_capacity
        .checked_add(sprite_capacity)
        .and_then(|total| total.checked_add(tile_capacity))
        .ok_or_else(|| rejected("too many world sprite slots"))?;
    let (reader, contribution) =
        AssetReader::prepare(new_assets, cooked, &mut scene, (&new_test_game, false))?;
    let loading = reader.loading.clone();
    let stats = contribution
        .as_ref()
        .map(thrum_asset_gpu::CookedAssets::stats);
    let (drawn, drawer) = drawn3d::prepare(&new_test_game, contribution.as_ref()).unzip();
    let still = {
        let game = host.source().game.borrow_mut();
        let link = game.dev_link.as_ref();
        link.is_some_and(|link| link.offscreen_extent.is_some())
    };
    let solids = host.source().solids.as_ref();
    let solids = solids.map(|solids| Solid::new(solids.reloaded(&new_test_game, new_capacity)));
    let (mut outside, mut parts) = (None, None);
    if let Some(solids) = &solids {
        let lease = contribution
            .as_ref()
            .map(thrum_asset_gpu::CookedAssets::lease);
        solids.read_assets(&new_test_game, soils, lease);
        let mut scene = solids.scene().map_err(FrameError::Render)?;
        (outside, parts) = outdoors::prepare(&new_test_game, &mut scene)?.unzip();
        pollster::block_on(host.replace_scene(scene, new_interface_config))
            .map_err(|error| picture::too_large(new_capacity, error))?;
    } else {
        pollster::block_on(host.replace_sprite_scene(scene, new_interface_config))?;
    }
    let over = super::overlay::over(&new_test_game, host.world_mut());
    let hills = super::lands::ground(solids.as_deref(), still);
    let sea = solids.as_ref().and_then(|solids| solids.cloud_sea());
    outdoors::attach(host, contribution, hills, parts, [sea, drawer, over])?;
    {
        let overlay = host.world_mut().overlay.clone();
        let source = host.source_mut();
        {
            let mut current = source.game.borrow_mut();
            content::replace(&mut current, new_test_game, &reader.catalog);
            if let Some(link) = current.dev_link.as_mut() {
                link.cooked = stats;
            }
        }
        source.assets = reader;
        source.solids = solids;
        source.drawn3d = drawn;
        source.outdoors = outside;
        source.overlay = overlay;
        source.retained = RefCell::new(Retained::new(new_capacity, sprite_capacity, tile_capacity));
        source.rows = Vec::with_capacity(new_capacity as usize + 32);
        source.changes.clear();
        source.picture = None;
        source.reload_generation = source.reload_generation.saturating_add(1);
        #[cfg(feature = "ui")]
        {
            source.interface.clone_from(&new_interface_display);
            source.bare = !new_has_interface;
        }
    }
    host.world_mut().loading = loading;
    #[cfg(feature = "ui")]
    {
        host.world_mut().interface = new_interface_display.filter(|_| new_has_interface);
    }
    Ok(())
}
