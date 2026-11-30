use std::{
    cell::RefCell,
    num::NonZeroU32,
    sync::{Arc, Mutex},
    time::Duration,
};

use thrum_app::{Edits, Game, GameError, Gpu, InlineWorld, PointerEvent, Prepared};
use thrum_asset_gpu::CookedSource;
use thrum_controls::Controls;
use thrum_core::{
    ClockConfig, ClockState, TickClock,
    sim::{PublicationPage, WorldAdvance, WorldPublication},
};
use thrum_render::{
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{
        FrameConfig, FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource,
        SpriteSceneRequests,
    },
    sprite::{
        EmbeddedSheet, SpriteAppearanceChange, SpriteFrame, SpritePicture, SpritePose, SpriteRect,
        SpriteRow, SpriteScene, SpriteSink, SpriteView,
    },
    synthetic::FrameLighting,
};

use super::{
    super::assets::Assets,
    hosted_assets::{AssetReader, sprite_pose},
};

use crate::{
    Camera2d, Color, Entity, Key, Player, Shape2d, Sprite, TestGame, Transform2d,
    data::Stored,
    frame::{camera::Target, look::Shape},
};

#[cfg(target_os = "macos")]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

pub(super) struct Hosted {
    game: Option<TestGame>,
    assets: Assets,
    cooked: Option<CookedSource>,
    input: SharedInput,
    controls: Controls,
    capture: bool,
    queue_pointer: bool,
    #[cfg(target_os = "macos")]
    window_witness: Option<std::fs::File>,
}

pub(super) type SharedInput = Arc<Mutex<Vec<DeviceEvent>>>;

pub(super) enum DeviceEvent {
    Key(Key, bool),
    Pointer(PointerEvent),
    FocusLost,
    Rewind(usize),
}

impl Hosted {
    pub(super) fn input(&self) -> SharedInput {
        Arc::clone(&self.input)
    }

    pub(super) fn new(game: TestGame, assets: Assets, cooked: Option<CookedSource>) -> Self {
        Self {
            game: Some(game),
            assets,
            cooked,
            input: Arc::default(),
            controls: Controls::new(),
            capture: false,
            queue_pointer: true,
            #[cfg(target_os = "macos")]
            window_witness: None,
        }
    }
    async fn prepare_scene<V: SceneSource<Arc<PublicationPage>>>(
        &mut self,
        gpu: Gpu<'_>,
        map_source: impl FnOnce(Source) -> V,
    ) -> Result<Prepared<World, V>, GameError> {
        let game = self
            .game
            .take()
            .ok_or_else(|| GameError::Rejected("game was already prepared".into()))?;
        let capacity = u32::try_from(game.runtime.read().capacity()).unwrap_or(u32::MAX);
        let settings = ClockConfig {
            tick_hz: NonZeroU32::new(game.authority.program.rate()).expect("validated tick rate"),
            max_queued_ticks: NonZeroU32::new(32).expect("nonzero queue"),
            max_ticks_per_call: NonZeroU32::new(32).expect("nonzero callback limit"),
        };
        let game = Arc::new(Mutex::new(game));
        let world = World {
            game: Arc::clone(&game),
            input: Arc::clone(&self.input),
            clock: TickClock::new(settings, Duration::ZERO).map_err(rejected)?,
            host_paused: false,
            overload: None,
        };
        // A game can put a shape and a cooked sprite on the same entity.
        // Keep their renderer slots distinct without growing shape-only hosts.
        let sprite_capacity = if self.assets.frames.is_empty() {
            0
        } else {
            capacity
        };
        let mut scene = SpriteScene::new(shape_sheet(), capacity.saturating_add(2048));
        scene.world_capacity = capacity
            .checked_add(sprite_capacity)
            .ok_or_else(|| rejected("too many world sprite slots"))?;
        let (assets, contribution) = AssetReader::prepare(
            std::mem::take(&mut self.assets),
            self.cooked.take(),
            &mut scene,
        )?;
        let source = Source {
            game,
            clock: Duration::ZERO,
            picture: None,
            rows: Vec::with_capacity(capacity as usize + 32),
            changes: Vec::new(),
            prior_submission: None,
            assets,
            tiles: RefCell::new(TileRows::default()),
            world_rows: RefCell::new(WorldRows {
                endpoint: None,
                shapes: vec![None; capacity as usize],
                sprites: vec![None; sprite_capacity as usize],
                visible_sprites: Vec::new(),
                sprite_slot_start: capacity,
            }),
        };
        let mut host = FrameHost::new_2d_preparing(
            gpu.capabilities,
            gpu.queue,
            FrameConfig {
                render_extent: gpu.surface.extent,
                surface: Some(gpu.surface),
            },
            world,
            map_source(source),
            scene,
            SpriteSceneRequests::default(),
        )
        .await?;
        if let Some(contribution) = contribution {
            host.set_scene_contribution(Box::new(contribution))?;
        }
        host.finish_preparation();
        Ok(Prepared::inline(host))
    }

    #[cfg(target_os = "macos")]
    pub(super) fn watch_window(&mut self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let mut file = std::fs::File::create(path)?;
        writeln!(file, "pid {}", std::process::id())?;
        self.window_witness = Some(file);
        Ok(())
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct ScreenEdits;

impl Edits for ScreenEdits {
    fn merge(self, _: Self) -> Self {
        self
    }

    fn is_empty(&self) -> bool {
        true
    }
}

impl Game for Hosted {
    type World = World;
    type Scene = Source;
    type Edits = ScreenEdits;
    type Readback = Option<crate::PointerCapture>;

    #[cfg(target_os = "macos")]
    fn mac_scene_kind(&self) -> thrum_render::runtime::SceneKind {
        thrum_render::runtime::SceneKind::TwoD
    }

    #[cfg(target_os = "macos")]
    fn inline_world(
        world: &mut World,
    ) -> Option<&mut dyn InlineWorld<Page = <World as FrameWorld>::Page>> {
        Some(world)
    }

    async fn prepare<'a>(
        &'a mut self,
        gpu: Gpu<'a>,
        _: Box<dyn Fn() + Send>,
    ) -> Result<Prepared<World, Source>, GameError> {
        self.prepare_scene(gpu, std::convert::identity).await
    }

    fn controls(&self) -> &Controls {
        &self.controls
    }
    fn controls_mut(&mut self) -> &mut Controls {
        &mut self.controls
    }

    fn key(
        &mut self,
        code: thrum_app::KeyCode,
        pressed: bool,
    ) -> Result<thrum_app::KeyResponse, GameError> {
        if let Some(key) = key(code) {
            self.input
                .lock()
                .expect("platform input")
                .push(DeviceEvent::Key(key, pressed));
            Ok(thrum_app::KeyResponse::Input)
        } else {
            Ok(thrum_app::KeyResponse::Ignored)
        }
    }

    fn pointer_capture(&self) -> Option<bool> {
        self.queue_pointer.then_some(self.capture)
    }

    fn pointer_event(&mut self, event: PointerEvent) {
        #[cfg(target_os = "macos")]
        if let PointerEvent::Captured(captured) = event
            && let Some(file) = &mut self.window_witness
        {
            use std::io::Write;
            drop(writeln!(file, "pointer {captured}"));
        }
        self.input
            .lock()
            .expect("platform input")
            .push(DeviceEvent::Pointer(event));
    }

    fn focus_lost(&mut self) -> Result<(), GameError> {
        self.input
            .lock()
            .expect("platform input")
            .push(DeviceEvent::FocusLost);
        Ok(())
    }

    fn take_edits(&mut self) -> (ScreenEdits, Option<bool>) {
        (ScreenEdits, None)
    }
    fn replay(&self) -> ScreenEdits {
        ScreenEdits
    }

    fn apply(host: &mut FrameHost<World, Source>, _: ScreenEdits) -> Result<(), GameError> {
        let prior = host.last_submission();
        let source = host.continuous_source_mut();
        source.prior_submission = prior;
        source.recycle_picture();
        Ok(())
    }

    fn readback(host: &FrameHost<World, Source>) -> Option<crate::PointerCapture> {
        let latest = host.last_submission();
        let source = host.source();
        let mut game = source.game.lock().expect("SDK world");
        if latest != source.prior_submission && source.picture.is_some() {
            game.screen().__picture_submitted();
        }
        game.capture_request()
    }

    fn observe(&mut self, capture: Option<crate::PointerCapture>) {
        if let Some(capture) = capture {
            self.capture = capture == crate::PointerCapture::Acquire;
        }
    }
}

fn rejected(error: impl std::fmt::Display) -> GameError {
    GameError::Rejected(error.to_string())
}

pub(super) struct World {
    game: Arc<Mutex<TestGame>>,
    input: SharedInput,
    clock: TickClock,
    host_paused: bool,
    overload: Option<u64>,
}

impl World {
    pub(super) fn witness(&self) -> serde_json::Value {
        let game = self.game.lock().expect("SDK world");
        let state = &game.authority.state;
        let tick = game.runtime.tick();
        let previous = game
            .runtime
            .latest()
            .and_then(|page| page.previous_id().map(|id| id.tick));
        let character = game.character(Player::FIRST).ok();
        let pose = character.and_then(|entity| game.get::<Transform2d>(entity).ok());
        let active = character.and_then(|entity| {
            game.screen
                .looks
                .borrow()
                .dressing
                .get(&entity)
                .and_then(|dressing| dressing.playing)
        });
        let camera = game.screen.value::<Camera2d>().unwrap_or_default();
        let mut scene_references = Vec::new();
        let content = &game.authority.program.content;
        let scene_type = state.scene_value.as_ref().map(|value| {
            value.0.visit_content_ids(&mut |kind, key| {
                if let Some(name) = content.reference_name(kind, key) {
                    scene_references.push(name);
                }
            });
            value.0.name()
        });
        let (set, _) = game.authority.program.level(state.scene);
        let mut tile_sheets = std::collections::BTreeSet::new();
        state.level.visit_drawn(set, content, |sheet, _, _, _, _| {
            tile_sheets.insert(sheet.to_owned());
        });
        serde_json::json!({
            "commit_tick": tick,
            "previous_tick": previous,
            "game_tick": state.tick_number(tick),
            "paused": state.paused(),
            "cut": character.is_some_and(|entity| state.cuts.contains(&entity)),
            "pose": pose.map(|at| [at.position.x.float(), at.position.y.float()]),
            "clip": active.map(|playing| playing.clip.label.unwrap_or("clip")),
            "camera": camera.centre,
            "damping": camera.damping.num().float(),
            "bursts": game.screen.looks.borrow().bursts.len(),
            "tile_sheets": tile_sheets,
            "scene_type": scene_type,
            "scene_references": scene_references,
            "scene": state.scene,
        })
    }
}

impl FrameWorld for World {
    type Page = Arc<PublicationPage>;

    fn source(&self) -> SourceTick {
        let game = self.game.lock().expect("SDK world");
        let page = game.runtime.latest().expect("published SDK world");
        SourceTick {
            epoch: page.id().epoch.0,
            timeline: page.timeline(),
            tick: game.runtime.tick(),
        }
    }

    fn has_current_page(&self) -> bool {
        self.game
            .lock()
            .expect("SDK world")
            .runtime
            .has_current_publication()
    }

    fn is_threaded(&self) -> bool {
        false
    }

    fn advance(&mut self, now: Duration) -> Result<WorldAdvance, FrameError> {
        let started = Instant::now();
        let mut game = self.game.lock().expect("SDK world");
        game.screen.observed = now;
        for event in self.input.lock().expect("platform input").drain(..) {
            let input = &mut game.screen.input;
            match event {
                DeviceEvent::Key(key, pressed) => input.key(key, pressed),
                DeviceEvent::Pointer(PointerEvent::Captured(captured)) => input.captured(captured),
                DeviceEvent::Pointer(PointerEvent::Position(at)) => input.pointer(at, 0.0),
                DeviceEvent::Pointer(PointerEvent::Motion(delta)) => input.movement(delta),
                DeviceEvent::Pointer(PointerEvent::Button(button, pressed)) => {
                    if let Some(&key) =
                        [Key::MouseLeft, Key::MouseRight, Key::MouseMiddle].get(button)
                    {
                        input.key(key, pressed);
                    }
                }
                DeviceEvent::FocusLost => input.release_all(),
                DeviceEvent::Rewind(ticks) => {
                    game.rewind(ticks)
                        .map_err(|error| FrameError::World(error.to_string()))?;
                }
            }
        }
        let paused = game.authority.state.paused();
        let request = game.inputs.pause.is_some();
        let mut completed = 0;
        let mut queued = 0;
        if !self.host_paused && (request || (paused && !game.inputs.roster.is_empty())) {
            game.step()
                .map_err(|error| FrameError::World(error.to_string()))?;
            completed = 1;
            if game.authority.state.paused() {
                self.clock.pause();
            } else if self.clock.state() != ClockState::Active {
                self.clock
                    .resume(now)
                    .map_err(|error| FrameError::World(error.to_string()))?;
            }
        } else if !paused {
            let report = self
                .clock
                .advance(now, u32::MAX, || game.step())
                .map_err(|error| FrameError::World(error.to_string()))?;
            if let Some(error) = report.step_error {
                return Err(FrameError::World(error.to_string()));
            }
            completed = report.completed;
            queued = report.queued;
            if report.state == ClockState::Overloaded {
                self.overload.get_or_insert(report.refused_on_overload);
            }
        }
        Ok(WorldAdvance {
            tick: game.runtime.tick(),
            overload: self.overload,
            completed_ticks: completed,
            queued_ticks: queued,
            projected_changes: 0,
            projection_lost_ticks: 0,
            skipped_publications: 0,
            recovered_publication: false,
            tick_cpu: started.elapsed(),
        })
    }

    fn publication(&mut self) -> Result<WorldPublication<Self::Page>, FrameError> {
        let page = self
            .game
            .lock()
            .expect("SDK world")
            .runtime
            .latest()
            .ok_or(FrameError::InvalidState("SDK world has no publication"))?;
        Ok(WorldPublication {
            id: page.id(),
            timeline: page.timeline(),
            page,
        })
    }

    fn presentation_alpha_at(&self, lead: Duration) -> f32 {
        self.clock.presentation_alpha_at(lead)
    }

    fn display_phase_at(&self, lead: Duration) -> f32 {
        self.clock.display_phase_at(lead)
    }

    fn is_interpolating(&self) -> bool {
        self.clock.presentation_sample().is_interpolating()
    }

    fn tick_due_time(&self) -> Option<Duration> {
        self.clock.presentation_sample().tick_due_time()
    }
}

impl InlineWorld for World {
    fn pause(&mut self) -> Result<(), GameError> {
        self.host_paused = true;
        self.clock.pause();
        Ok(())
    }

    fn resume(&mut self, now: Duration) -> Result<(), GameError> {
        self.host_paused = false;
        self.overload = None;
        if !self
            .game
            .lock()
            .expect("SDK world")
            .authority
            .state
            .paused()
        {
            self.clock.resume(now).map_err(rejected)?;
        }
        Ok(())
    }
}

pub(super) struct Source {
    game: Arc<Mutex<TestGame>>,
    clock: Duration,
    picture: Option<Picture>,
    rows: Vec<SpriteRow>,
    changes: Vec<SpriteAppearanceChange>,
    prior_submission: Option<u64>,
    assets: AssetReader,
    tiles: RefCell<TileRows>,
    world_rows: RefCell<WorldRows>,
}

struct WorldRows {
    endpoint: Option<(thrum_core::sim::SnapshotId, u64)>,
    shapes: Vec<Option<PairedRow>>,
    sprites: Vec<Option<PairedRow>>,
    visible_sprites: Vec<PictureSprite>,
    sprite_slot_start: u32,
}

#[derive(Clone, Copy)]
struct PairedRow {
    generation: u64,
    current: SpriteRow,
    previous: Option<SpritePose>,
}

struct PictureSprite {
    slot: u32,
    generation: u64,
    entity: Entity,
    clip: Option<crate::ClipAsset>,
}

#[derive(Default)]
struct TileRows {
    recipe: Option<Arc<crate::level::Recipe>>,
    rows: Vec<SpriteRow>,
}

struct Picture {
    view: SpriteView,
    rows: Vec<SpriteRow>,
    changes: Vec<SpriteAppearanceChange>,
}

impl SceneSource<Arc<PublicationPage>> for Source {
    fn extract(&self, _: &mut RenderExtractor, _: &Arc<PublicationPage>) -> ExtractReport {
        ExtractReport::default()
    }

    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        Err(FrameError::InvalidState("the SDK game has a 2D camera"))
    }

    fn extract_sprites(&self, sink: &mut SpriteSink<'_>, page: &Arc<PublicationPage>) {
        let game = self.game.lock().expect("SDK world");
        let mut world_rows = self.world_rows.borrow_mut();
        let patch = world_rows.endpoint.is_some() && world_rows.endpoint == page.source_endpoint();
        let changed = page.dirty();
        let poses = changed.temporal::<Stored<Transform2d>>();
        let at_changed = changed.component::<Stored<Transform2d>>();
        let pose_changed =
            |slot| poses.binary_search(&slot).is_ok() || at_changed.binary_search(&slot).is_ok();
        let shapes_changed = changed.component::<Stored<Shape2d>>();
        page.visit2::<Stored<Transform2d>, Stored<Shape2d>>(|handle, stable, at, shape| {
            let cache = &mut world_rows.shapes[handle.slot as usize];
            let (Some(at), Some(shape)) = (at, shape) else {
                *cache = None;
                return;
            };
            if !patch
                || cache.is_none_or(|row| row.generation != handle.generation)
                || shapes_changed.binary_search(&handle.slot).is_ok()
                || pose_changed(handle.slot)
            {
                *cache = Some(PairedRow {
                    generation: handle.generation,
                    current: shape_row(shape.0, at.0),
                    previous: page
                        .previous_component::<Stored<Transform2d>>(handle)
                        .map(|at| SpritePose::from(shape_row(shape.0, at.0))),
                });
            }
            let entity = Entity(stable.0);
            if !game.authority.state.tree.is_disabled(entity)
                && let Some(row) = cache
            {
                let previous = if game.authority.state.cuts.contains(&entity) {
                    None
                } else {
                    row.previous
                };
                sink.push_pair(
                    handle.slot,
                    handle.generation,
                    stable.0,
                    row.current,
                    previous,
                );
            }
        });
        world_rows.visible_sprites.clear();
        if !world_rows.sprites.is_empty() {
            let sprites_changed = changed.component::<Stored<Sprite>>();
            page.visit2::<Stored<Transform2d>, Stored<Sprite>>(|handle, stable, at, sprite| {
                let cache = &mut world_rows.sprites[handle.slot as usize];
                let (Some(at), Some(sprite)) = (at, sprite) else {
                    *cache = None;
                    return;
                };
                if !patch
                    || cache.is_none_or(|row| row.generation != handle.generation)
                    || sprites_changed.binary_search(&handle.slot).is_ok()
                    || pose_changed(handle.slot)
                {
                    *cache = self.assets.sprite(sprite.0, at.0).map(|current| PairedRow {
                        generation: handle.generation,
                        current,
                        previous: page
                            .previous_component::<Stored<Transform2d>>(handle)
                            .map(|at| sprite_pose(at.0)),
                    });
                }
                let entity = Entity(stable.0);
                if !game.authority.state.tree.is_disabled(entity)
                    && let Some(row) = *cache
                {
                    let slot = world_rows.sprite_slot_start + handle.slot;
                    let previous = if game.authority.state.cuts.contains(&entity) {
                        None
                    } else {
                        row.previous
                    };
                    sink.push_pair(slot, handle.generation, stable.0, row.current, previous);
                    // A frame function can select any sprite at runtime.
                    sink.allow_picture_transform(slot);
                    world_rows.visible_sprites.push(PictureSprite {
                        slot,
                        generation: handle.generation,
                        entity,
                        clip: sprite.0.clip,
                    });
                }
            });
        }
        world_rows.endpoint = Some((page.id(), page.timeline()));
        self.extract_tiles(&game);
    }

    fn sprite_view(
        &self,
        _: SourceTick,
        _: f32,
        extent: [u32; 2],
    ) -> Result<SpriteView, FrameError> {
        let game = self.game.lock().expect("SDK world");
        let state = &game.authority.state;
        let camera = if game.shown_scene == Some((state.scene, state.scene_entered)) {
            game.screen.value::<Camera2d>().unwrap_or_default()
        } else {
            game.views[state.scene].camera
        };
        Ok(camera_view(camera, extent))
    }

    fn sprite_picture(
        &mut self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<SpritePicture<'_>, FrameError> {
        self.recycle_picture();
        let next = self
            .picture(source, alpha, extent)
            .map_err(FrameError::Scene)?;
        let picture = self.picture.insert(next);
        Ok(SpritePicture {
            frame: SpriteFrame {
                view: picture.view,
                rows: &picture.rows,
            },
            changes: &picture.changes,
        })
    }
}

impl Source {
    fn recycle_picture(&mut self) {
        if let Some(mut picture) = self.picture.take() {
            picture.rows.clear();
            self.rows = picture.rows;
            picture.changes.clear();
            self.changes = picture.changes;
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "surface dimensions fit a float")]
    fn picture(
        &mut self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<Picture, String> {
        let mut game = self.game.lock().expect("SDK world");
        let page = game
            .runtime
            .latest()
            .filter(|page| {
                let id = page.id();
                id.epoch.0 == source.epoch
                    && id.tick == source.tick
                    && page.timeline() == source.timeline
            })
            .ok_or("the published pair changed before the frame ran")?;
        let scene = (
            game.authority.state.scene,
            game.authority.state.scene_entered,
        );
        let entering = game.shown_scene != Some(scene);
        let now = game.screen.observed;
        let dt = now
            .saturating_sub(std::mem::replace(&mut self.clock, now))
            .as_secs_f32();
        game.draw_sample(dt, Some(alpha))
            .map_err(|error| error.to_string())?;
        let mut camera = game.screen.value::<Camera2d>().unwrap_or_default();
        let target = match camera.target {
            Target::Point => None,
            Target::Character => game
                .authority
                .state
                .roster
                .get(Player::FIRST)
                .and_then(|entry| entry.character),
            Target::Entity(entity) => Some(entity),
        };
        if let Some(target) = target {
            page.visit(|handle, stable| {
                if stable.0 == target.0
                    && let Some(at) = page.component::<Stored<Transform2d>>(handle)
                {
                    let previous = page
                        .previous_component::<Stored<Transform2d>>(handle)
                        .map_or(at.0, |previous| previous.0);
                    let p = if game.authority.state.cuts.contains(&target) {
                        [at.0.position.x.float(), at.0.position.y.float()]
                    } else {
                        sample(at.0, previous, alpha)
                    };
                    let damping = camera.damping.num().float();
                    let follow = if entering
                        || damping <= 0.0
                        || game.authority.state.cuts.contains(&target)
                    {
                        1.0
                    } else {
                        1.0 - (-dt / damping).exp()
                    };
                    for (centre, to) in camera.centre.iter_mut().zip(p) {
                        *centre += (to - *centre) * follow;
                    }
                }
            });
        }
        game.screen.set_value(camera);
        let extent = extent.map(|axis| axis as f32);
        let (density, exact) = camera.bounds(extent);
        let centre = camera.centre.map(f64::from);
        let mut rows = std::mem::take(&mut self.rows);
        let world_extent = extent.map(|axis| axis / density);
        rows.push(rectangle(
            camera.centre,
            world_extent,
            game.views[game.authority.state.scene].background,
            i32::MIN,
        ));
        if let Some([width, height]) = exact {
            for axis in 0..2 {
                let region = [width, height];
                let bar = (world_extent[axis] - region[axis]) / 2.0;
                if bar > 0.0 {
                    for sign in [-1.0, 1.0] {
                        let mut middle = camera.centre;
                        middle[axis] += sign * (world_extent[axis] + region[axis]) / 4.0;
                        let mut size = world_extent;
                        size[axis] = bar;
                        rows.push(rectangle(
                            middle,
                            size,
                            Color::rgb(0.006, 0.009, 0.018),
                            i32::MAX,
                        ));
                    }
                }
            }
        }
        let state = &game.authority.state;
        rows.extend_from_slice(&self.tiles.borrow().rows);
        let looks = game.screen.looks.borrow();
        let game_time = crate::Seconds::from_ticks(
            state.tick_number(page.id().tick),
            game.authority.program.rate(),
        )
        .num()
        .float();
        let mut changes = std::mem::take(&mut self.changes);
        for sprite in &self.world_rows.borrow().visible_sprites {
            let dressing = looks.dressing.get(&sprite.entity);
            if dressing.is_none() && sprite.clip.is_none() {
                continue;
            }
            let frame = if let Some(playing) = dressing.and_then(|value| value.playing) {
                self.assets
                    .clip_frame(playing.clip, (game.screen.seconds - playing.since).max(0.0))
            } else {
                sprite
                    .clip
                    .and_then(|clip| self.assets.clip_frame(clip, game_time))
            };
            changes.push(SpriteAppearanceChange {
                slot: sprite.slot,
                generation: sprite.generation,
                identity: sprite.entity.0,
                frame,
                tint: dressing
                    .and_then(|value| value.tint)
                    .map(|color| color.0.map(crate::Num::float)),
                flash: dressing
                    .and_then(|value| value.flash_until)
                    .filter(|&until| until > game.screen.seconds)
                    .map(|_| [1.0; 4]),
                scale_multiplier: dressing
                    .and_then(|value| value.scale)
                    .map(|scale| [scale; 2]),
                pivot_offset: dressing.and_then(|value| value.offset),
                flip_x: dressing.is_some_and(|value| value.flip),
                hidden: dressing.is_some_and(|value| value.hidden),
            });
        }
        for burst in &looks.bursts {
            let center = [burst.position.x.float(), burst.position.y.float()];
            rows.push(rectangle(
                center,
                [0.28, 0.14],
                if burst.effect == crate::EffectAsset::new("jump_dust") {
                    Color::rgb(0.9, 0.7, 0.4)
                } else {
                    Color::rgb(0.8, 0.85, 1.0)
                },
                2,
            ));
        }
        Ok(Picture {
            view: SpriteView {
                centre,
                pixels_per_unit: density,
            },
            rows,
            changes,
        })
    }

    fn extract_tiles(&self, game: &TestGame) {
        let mut tiles = self.tiles.borrow_mut();
        let state = &game.authority.state;
        if !tiles
            .recipe
            .as_ref()
            .is_some_and(|recipe| Arc::ptr_eq(recipe, &state.level))
        {
            tiles.rows.clear();
            let (set, _) = game.authority.program.level(state.scene);
            state.level.visit_drawn(
                set,
                &game.authority.program.content,
                |sheet, tile, at, size, top| {
                    let Some(tile) = self
                        .assets
                        .catalog
                        .tiles
                        .get(sheet)
                        .and_then(|tiles| tiles.get(tile))
                    else {
                        return;
                    };
                    let frame = if top {
                        tile.top.as_ref().unwrap_or(&tile.fill)
                    } else {
                        &tile.fill
                    };
                    let pos = [f64::from(at.x.float()), f64::from(at.y.float())];
                    if let Some(mut row) = self.assets.frame(frame, pos) {
                        row.layer = -5;
                        row.scale = [size.float(); 2];
                        tiles.rows.push(row);
                    }
                },
            );
            tiles.recipe = Some(Arc::clone(&state.level));
        }
    }
}

#[expect(clippy::cast_precision_loss, reason = "surface dimensions fit a float")]
fn camera_view(camera: Camera2d, extent: [u32; 2]) -> SpriteView {
    SpriteView {
        centre: camera.centre.map(f64::from),
        pixels_per_unit: camera.bounds(extent.map(|axis| axis as f32)).0,
    }
}

fn sample(new: Transform2d, previous: Transform2d, alpha: f32) -> [f32; 2] {
    let from = [previous.position.x.float(), previous.position.y.float()];
    let to = [new.position.x.float(), new.position.y.float()];
    [0, 1].map(|axis| from[axis] + alpha * (to[axis] - from[axis]))
}

fn rectangle(centre: [f32; 2], size: [f32; 2], color: Color, layer: i32) -> SpriteRow {
    SpriteRow {
        layer,
        scale: size,
        tint: color.0.map(crate::Num::float),
        ..SpriteRow::new(
            0,
            [
                f64::from(centre[0] - size[0] / 2.0),
                f64::from(centre[1] + size[1] / 2.0),
            ],
        )
    }
}

fn shape_row(shape: Shape2d, at: Transform2d) -> SpriteRow {
    let mut row = rectangle(
        [at.position.x.float(), at.position.y.float()],
        [
            shape.size.x.float() * at.scale.float(),
            shape.size.y.float() * at.scale.float(),
        ],
        shape.color,
        0,
    );
    row.frame = match shape.shape {
        Shape::Rect => 0,
        Shape::Circle => 1,
        Shape::Triangle => 2,
    };
    row
}

fn shape_sheet() -> EmbeddedSheet {
    const SIDE: i32 = 16;
    let pixels: Vec<_> = (0..SIDE)
        .flat_map(|y| {
            (0..3).flat_map(move |shape| {
                (0..SIDE).flat_map(move |x| {
                    let dx = 2 * x + 1 - SIDE;
                    let dy = 2 * y + 1 - SIDE;
                    let visible = match shape {
                        1 => dx * dx + dy * dy < SIDE * SIDE,
                        2 => dx.abs() <= i32::midpoint(SIDE, dy),
                        _ => true,
                    };
                    if visible { [255; 4] } else { [0; 4] }
                })
            })
        })
        .collect();
    let side = SIDE.unsigned_abs();
    EmbeddedSheet {
        extent: [side * 3, side],
        rgba: pixels.into(),
        frames: (0..3)
            .map(|frame| SpriteRect {
                origin: [frame * side, 0],
                size: [side; 2],
            })
            .collect(),
        texels_per_unit: 16.0,
    }
}

fn key(code: thrum_app::KeyCode) -> Option<Key> {
    use thrum_app::KeyCode as K;
    Some(match code {
        K::KeyA => Key::A,
        K::KeyB => Key::B,
        K::KeyC => Key::C,
        K::KeyD => Key::D,
        K::KeyE => Key::E,
        K::KeyF => Key::F,
        K::KeyG => Key::G,
        K::KeyH => Key::H,
        K::KeyI => Key::I,
        K::KeyJ => Key::J,
        K::KeyK => Key::K,
        K::KeyL => Key::L,
        K::KeyM => Key::M,
        K::KeyN => Key::N,
        K::KeyO => Key::O,
        K::KeyP => Key::P,
        K::KeyQ => Key::Q,
        K::KeyR => Key::R,
        K::KeyS => Key::S,
        K::KeyT => Key::T,
        K::KeyU => Key::U,
        K::KeyV => Key::V,
        K::KeyW => Key::W,
        K::KeyX => Key::X,
        K::KeyY => Key::Y,
        K::KeyZ => Key::Z,
        K::Space => Key::Space,
        K::Enter => Key::Enter,
        K::ArrowLeft => Key::Left,
        K::ArrowRight => Key::Right,
        K::ArrowUp => Key::Up,
        K::ArrowDown => Key::Down,
        K::Escape => Key::Escape,
        K::Tab => Key::Tab,
        _ => return None,
    })
}

#[cfg(test)]
mod allocation_proof;

#[cfg(test)]
mod appearance_tests;
