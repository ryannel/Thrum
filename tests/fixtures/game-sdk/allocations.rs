// Compiled beside the unmodified Rockfall main by scripts/game_sdk_proof.py.
// The direct route consumes the starter's authored random inputs recorded
// before counting, then independently drives control, fall and lifecycle.

use std::{convert::Infallible, num::NonZeroUsize, result::Result, sync::Arc, time::Duration};

use thrum::TestGame;
use thrum_app::{Edits, Game as App, GameError, Gpu, Prepared, offscreen::Offscreen};
use thrum_controls::Controls as Panel;
use thrum_core::{
    StableId, WorldEpoch,
    sim::{
        Access, AccessKey, AccessMode, ComponentKey, ComponentRegistry, ComponentSchemaId, Edit,
        EditWriter, GameRuntime, HistoryGame, PublicationPage, ReadPermit, RegisteredSystem,
        RuntimeHistory, Stage, StructuralPermit, SystemId, SystemSpec, TickGame, WorldAdvance,
        WorldPublication, WorldRead, WritePermit,
    },
};
use thrum_render::{
    capabilities::{DeviceRecipe, OpenedDevice},
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{
        FrameConfig, FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource,
        SpriteSceneRequests,
    },
    sprite::{
        EmbeddedSheet, SpriteFrame, SpritePose, SpriteRect, SpriteRow, SpriteScene, SpriteSink,
        SpriteView,
    },
    synthetic::FrameLighting,
};
use thrum_test_support::allocations::{Allocations, CountingAllocator, count};

type Failure = Box<dyn std::error::Error>;

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

const SHIP: StableId = StableId(0);
const STRUCTURE: u64 = 1;
const MOVE: SystemId = SystemId(1);
const PERIOD: Duration = Duration::from_nanos(16_666_667);
const HISTORY: usize = 512;
const WARM: u32 = 560;
const SAMPLES: u32 = 120;
const END: u32 = WARM + SAMPLES;

#[derive(Clone, Copy, PartialEq)]
struct Body {
    at: Vec2,
    fall_by: Option<Num>,
}

struct Reference {
    read: ReadPermit<Body>,
    write: WritePermit<Body>,
    edit: StructuralPermit,
    drops: Arc<Vec<(u64, Body)>>,
}

#[derive(Default)]
struct Candidate {
    spawn: Option<Body>,
}

impl TickGame for Reference {
    type Error = Infallible;
    type Candidate = Candidate;
    type ParallelOutput = ();

    fn reset_candidate(&self, candidate: &mut Candidate) {
        candidate.spawn = None;
    }
    fn reset_parallel_output(&self, (): &mut ()) {}
    fn merge_parallel(
        &self,
        _: SystemId,
        (): &mut (),
        _: &mut Candidate,
        _: u64,
        _: &mut EditWriter<'_, Candidate>,
    ) {
    }
    fn apply(&mut self, _: &WorldRead<'_>, _: u64, _: &Candidate) {}
}

impl HistoryGame for Reference {
    type HistoryState = ();
    type HistoryRecord = ();
    type TickRequest = ();

    fn history_revision(&self) -> u64 {
        0
    }
    fn history_state(&self) -> &() {
        &()
    }
    fn restore_history_state(&mut self, (): &()) {}
    fn new_history_record(&self) {}
    fn record_history_tick(&self, (): &(), (): &mut ()) {}
    fn prepare_history_tick(
        &mut self,
        _: &GameRuntime<Self>,
        _: u64,
        (): &(),
    ) -> Result<(), Infallible> {
        Ok(())
    }
}

struct DirectWorld {
    runtime: GameRuntime<Reference>,
    game: Reference,
    candidate: Candidate,
    history: RuntimeHistory<(), ()>,
}

impl DirectWorld {
    fn new(drops: Arc<Vec<(u64, Body)>>) -> Result<Self, Failure> {
        let mut registry = ComponentRegistry::default();
        registry.register::<Body>(ComponentSchemaId(1))?;
        registry.select_publication::<Body>(true)?;
        let spec = SystemSpec {
            id: MOVE,
            stage: Stage::Simulate,
            accesses: vec![
                Access {
                    key: AccessKey::Component(ComponentKey::of::<Body>()),
                    mode: AccessMode::Write,
                },
                Access {
                    key: AccessKey::External(STRUCTURE),
                    mode: AccessMode::Write,
                },
            ],
            after: Vec::new(),
        };
        let system = RegisteredSystem::direct(
            spec,
            |game: &Reference, world, _, tick, scratch: &mut Candidate, edits| {
                let capacity = world.read().capacity();
                for slot in 0..capacity as u32 {
                    let view = world.read();
                    let Some(row) = view.live_at_slot(slot) else {
                        continue;
                    };
                    let id = row.stable_id();
                    let handle = row.handle();
                    let mut body = world.with(&game.read, handle, |body| *body).unwrap();
                    if let Some(distance) = body.fall_by {
                        body.at.y -= distance;
                        if body.at.y < -10 {
                            edits.push(Edit::despawn(&game.edit, handle));
                            continue;
                        }
                    } else {
                        debug_assert_eq!(id, SHIP);
                        let axis = if direction(tick) { 9 } else { -9 };
                        body.at.x = (body.at.x + Num::from(axis) * (num(1.0) / num(60.0)))
                            .clamp(num(-11.25), num(11.25));
                    }
                    world.put(&game.write, handle, body).unwrap();
                }
                if let Some(&(_, spawn)) = game.drops.iter().find(|&&(at, _)| at == tick) {
                    scratch.spawn = Some(spawn);
                    edits.push(Edit::spawn(
                        &game.edit,
                        StableId(u128::from(tick)),
                        0,
                        |scratch, _, row| row.add(scratch.spawn.unwrap()).map(|_| ()),
                    ));
                }
                Ok(())
            },
        );
        let mut runtime = GameRuntime::new_published_with_rule_boundaries(
            WorldEpoch(0),
            Game::DEFAULT_MAX_ENTITIES as usize,
            registry,
            vec![system],
        )?;
        runtime.seed(SHIP, |row| {
            row.add(Body {
                at: vec2(0, -7),
                fall_by: None,
            })
            .map(|_| ())
        })?;
        let mut game = Reference {
            read: runtime.read_permit(MOVE)?,
            write: runtime.write_permit(MOVE)?,
            edit: runtime.structural_permit(MOVE, STRUCTURE)?,
            drops,
        };
        let mut candidate = Candidate::default();
        runtime.publish_initial(&mut game, &mut candidate);
        let history = RuntimeHistory::new(&runtime, &game, NonZeroUsize::new(HISTORY).unwrap());
        Ok(Self {
            runtime,
            game,
            candidate,
            history,
        })
    }

    fn step(&mut self) -> Result<u64, Failure> {
        self.history
            .step(&mut self.runtime, &mut self.game, &mut self.candidate, &())?;
        Ok(self.runtime.tick())
    }
}

impl FrameWorld for DirectWorld {
    type Page = Arc<PublicationPage>;

    fn source(&self) -> SourceTick {
        let page = self.runtime.latest().unwrap();
        SourceTick {
            epoch: page.id().epoch.0,
            tick: page.id().tick,
            timeline: page.timeline(),
        }
    }
    fn has_current_page(&self) -> bool {
        self.runtime.has_current_publication()
    }
    fn is_threaded(&self) -> bool {
        false
    }
    fn advance(&mut self, _: Duration) -> Result<WorldAdvance, FrameError> {
        let tick = self
            .step()
            .map_err(|error| FrameError::World(error.to_string()))?;
        Ok(WorldAdvance {
            tick,
            completed_ticks: 1,
            overload: None,
            queued_ticks: 0,
            projected_changes: 0,
            projection_lost_ticks: 0,
            skipped_publications: 0,
            recovered_publication: false,
            tick_cpu: Duration::ZERO,
        })
    }
    fn publication(&mut self) -> Result<WorldPublication<Self::Page>, FrameError> {
        let page = self.runtime.latest().unwrap();
        Ok(WorldPublication {
            id: page.id(),
            timeline: page.timeline(),
            page,
        })
    }
    fn presentation_alpha_at(&self, _: Duration) -> f32 {
        0.0
    }
    fn display_phase_at(&self, _: Duration) -> f32 {
        0.0
    }
    fn is_interpolating(&self) -> bool {
        true
    }
    fn tick_due_time(&self) -> Option<Duration> {
        Some(PERIOD)
    }
}

fn float(n: Num) -> f32 {
    (n * num(1_000_000.0)).to_i32() as f32 * 0.000_001
}

fn shape(body: Body) -> SpriteRow {
    let (frame, width, tint) = if body.fall_by.is_none() {
        (2, 1.4, [0.25, 0.9, 0.83, 1.0])
    } else {
        (1, 0.75, [0.86, 0.37, 0.26, 1.0])
    };
    SpriteRow {
        tint,
        scale: [width; 2],
        ..SpriteRow::new(
            frame,
            [f64::from(float(body.at.x)), f64::from(float(body.at.y))],
        )
    }
}

struct DirectScene {
    last: std::cell::Cell<Option<SourceTick>>,
    background: [SpriteRow; 1],
}

impl SceneSource<Arc<PublicationPage>> for DirectScene {
    fn extract(&self, _: &mut RenderExtractor, _: &Arc<PublicationPage>) -> ExtractReport {
        unreachable!("2D scene")
    }
    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        unreachable!("2D scene")
    }
    fn extract_sprites(&self, sink: &mut SpriteSink<'_>, page: &Arc<PublicationPage>) {
        let source = SourceTick {
            epoch: page.id().epoch.0,
            timeline: page.timeline(),
            tick: page.id().tick,
        };
        let visit = |sink: &mut SpriteSink<'_>, slot| {
            let Some(handle) = page.handle(slot) else {
                sink.remove(slot);
                return;
            };
            let id = page.stable_id(slot).unwrap();
            let row = shape(*page.component::<Body>(handle).unwrap());
            let prior = page
                .previous_component::<Body>(handle)
                .map(|body| SpritePose::from(shape(*body)));
            sink.push_pair(slot, handle.generation, id.0, row, prior);
        };
        if self
            .last
            .replace(Some(source))
            .is_some_and(|last| sink.retain_unchanged(last))
        {
            let dirty = page.dirty();
            for &slot in dirty.structural() {
                visit(sink, slot);
            }
            for &slot in dirty.component::<Body>() {
                if dirty.structural().binary_search(&slot).is_err() {
                    visit(sink, slot);
                }
            }
            for &slot in dirty.temporal::<Body>() {
                if dirty.structural().binary_search(&slot).is_err()
                    && dirty.component::<Body>().binary_search(&slot).is_err()
                {
                    visit(sink, slot);
                }
            }
        } else {
            page.visit(|handle, _| visit(sink, handle.slot));
        }
    }
    fn sprites(&self, _: SourceTick, _: f32, _: [u32; 2]) -> Result<SpriteFrame<'_>, FrameError> {
        Ok(SpriteFrame {
            view: SpriteView {
                centre: [0.0; 2],
                pixels_per_unit: 20.0,
            },
            rows: &self.background,
        })
    }
}

fn sheet() -> EmbeddedSheet {
    let side = 16_i32;
    let rgba: Vec<_> = (0..side)
        .flat_map(|y| {
            (0..3).flat_map(move |frame| {
                (0..side).flat_map(move |x| {
                    let dx = 2 * x + 1 - side;
                    let dy = 2 * y + 1 - side;
                    let visible = match frame {
                        1 => dx * dx + dy * dy < side * side,
                        2 => dx.abs() <= i32::midpoint(side, dy),
                        _ => true,
                    };
                    [if visible { 255 } else { 0 }; 4]
                })
            })
        })
        .collect();
    EmbeddedSheet {
        extent: [48, 16],
        rgba: rgba.into(),
        texels_per_unit: 16.0,
        frames: [0, 1, 2, 0]
            .into_iter()
            .map(|f| SpriteRect {
                origin: [f * 16, 0],
                size: [16; 2],
            })
            .collect(),
    }
}

#[derive(Clone, Default)]
struct NoEdits;
impl Edits for NoEdits {
    fn merge(self, _: Self) -> Self {
        self
    }
    fn is_empty(&self) -> bool {
        true
    }
}

struct DirectApp {
    world: Option<DirectWorld>,
    panel: Panel,
}

impl App for DirectApp {
    type World = DirectWorld;
    type Scene = DirectScene;
    type Edits = NoEdits;
    type Readback = ();

    async fn prepare<'a>(
        &'a mut self,
        gpu: Gpu<'a>,
        _: Box<dyn Fn() + Send>,
    ) -> Result<Prepared<DirectWorld, DirectScene>, GameError> {
        let mut scene = SpriteScene::new(sheet(), Game::DEFAULT_MAX_ENTITIES + 2048);
        scene.sheets[0].centred_frames = vec![1, 2, 3];
        scene.world_capacity = Game::DEFAULT_MAX_ENTITIES;
        let mut background = SpriteRow::new(0, [-12.0, 9.0]);
        background.layer = i32::MIN;
        background.scale = [24.0, 18.0];
        background.tint = [0.035, 0.055, 0.1, 1.0];
        let mut host = FrameHost::new_2d_preparing(
            gpu.capabilities,
            gpu.queue,
            FrameConfig {
                render_extent: gpu.surface.extent,
                surface: Some(gpu.surface),
            },
            self.world.take().unwrap(),
            DirectScene {
                last: Default::default(),
                background: [background],
            },
            scene,
            SpriteSceneRequests::default(),
        )
        .await?;
        host.finish_preparation();
        Ok(Prepared::inline(host))
    }
    fn controls(&self) -> &Panel {
        &self.panel
    }
    fn controls_mut(&mut self) -> &mut Panel {
        &mut self.panel
    }
    fn take_edits(&mut self) -> (NoEdits, Option<bool>) {
        (NoEdits, None)
    }
    fn replay(&self) -> NoEdits {
        NoEdits
    }
    fn apply(_: &mut FrameHost<DirectWorld, DirectScene>, _: NoEdits) -> Result<(), GameError> {
        Ok(())
    }
    fn readback(_: &FrameHost<DirectWorld, DirectScene>) {}
    fn observe(&mut self, (): ()) {}
}

fn direction(tick: u64) -> bool {
    ((tick - 1) / 60).is_multiple_of(2)
}

fn turn(frame: u32) -> Option<(Key, Key)> {
    if (frame - 1).is_multiple_of(60) {
        Some(if direction(u64::from(frame)) {
            (Key::D, Key::A)
        } else {
            (Key::A, Key::D)
        })
    } else {
        None
    }
}
fn sdk_tick(game: &mut TestGame, at: u32) -> thrum::Result {
    if let Some((press, release)) = turn(at) {
        game.screen().key(release, false);
        game.screen().key(press, true);
    }
    game.step()
}

fn inputs() -> Result<Arc<Vec<(u64, Body)>>, Failure> {
    let mut sdk = game().test()?;
    let mut seen = std::collections::BTreeSet::new();
    let mut drops = Vec::new();
    seen.insert(sdk.character(Player::FIRST)?);
    for tick in 1..=END {
        sdk_tick(&mut sdk, tick)?;
        for actor in sdk.find::<With<rules::Rock>>() {
            if seen.insert(actor) {
                let at = sdk.get::<Transform2d>(actor)?.position;
                let speed = sdk.get::<rules::Rock>(actor)?.0;
                let fall_by = Some(speed * (num(1.0) / num(60.0)));
                drops.push((u64::from(tick), Body { at, fall_by }));
            }
        }
    }
    assert!(drops.len() >= 7);
    Ok(Arc::new(drops))
}

fn verify(reference: &DirectWorld, sdk: &TestGame) -> Result<(), Failure> {
    let actors = sdk.find::<With<Transform2d>>();
    let mut direct_poses = Vec::new();
    let page = reference.runtime.latest().unwrap();
    page.visit(|handle, stable| {
        direct_poses.push((stable, page.component::<Body>(handle).unwrap().at))
    });
    direct_poses.sort_unstable_by_key(|&(id, _)| id.0);
    assert_eq!(actors.len(), direct_poses.len());
    for (actor, (_, direct)) in actors.into_iter().zip(direct_poses) {
        let sdk_pos = sdk.get::<Transform2d>(actor)?.position;
        assert_eq!(sdk_pos, direct);
    }
    Ok(())
}

fn frame_totals(drops: Arc<Vec<(u64, Body)>>) -> Result<Allocations, Failure> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let mut offscreen = Offscreen::new(
        DirectApp {
            world: Some(DirectWorld::new(drops)?),
            panel: Panel::new(),
        },
        &device,
        &capabilities,
        &queue,
        [480, 360],
    )?;
    let mut submit = |frame| -> Result<(), Failure> {
        let report = offscreen.step_at(PERIOD * frame)?;
        assert!(report.submitted);
        assert_eq!(report.tick, u64::from(frame));
        while offscreen.pending_frames() != 0 {
            offscreen.completed()?;
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    };
    for frame in 1..=WARM {
        submit(frame)?;
    }
    let (result, totals) = count(|| {
        for frame in WARM + 1..=END {
            submit(frame)?;
        }
        Ok::<(), Failure>(())
    });
    result?;
    Ok(totals)
}

#[test]
fn actual_rockfall_and_direct_engine() -> Result<(), Failure> {
    let drops = inputs()?;
    let mut sdk = game().test()?;
    let mut reference = DirectWorld::new(Arc::clone(&drops))?;
    let mut sdk_ticks = Allocations::default();
    let mut direct_ticks = Allocations::default();
    let mut extra_lifecycle = 0_i64;
    let mut extra_other = 0_i64;
    let mut prior = sdk.find::<With<Transform2d>>().len();
    for tick in 1..=END {
        let (sdk_result, sdk_count) = count(|| sdk_tick(&mut sdk, tick));
        let (direct_result, direct_count) = count(|| reference.step());
        sdk_result?;
        direct_result?;
        verify(&reference, &sdk)?;
        let live = sdk.find::<With<Transform2d>>().len();
        if tick > WARM {
            sdk_ticks.count += sdk_count.count;
            sdk_ticks.bytes += sdk_count.bytes;
            sdk_ticks.largest = sdk_ticks.largest.max(sdk_count.largest);
            direct_ticks.count += direct_count.count;
            direct_ticks.bytes += direct_count.bytes;
            direct_ticks.largest = direct_ticks.largest.max(direct_count.largest);
            let extra = sdk_count.count as i64 - direct_count.count as i64;
            if prior == live {
                extra_other += extra;
            } else {
                extra_lifecycle += extra;
            }
        }
        prior = live;
    }
    println!(
        "compared all {END} endpoints; {} random spawn inputs; warmed {WARM} ticks with {HISTORY} retained",
        drops.len()
    );
    println!("ticks=120 sdk={sdk_ticks:?} engine={direct_ticks:?}");
    println!(
        "SDK extra allocation calls: spawn/despawn ticks={extra_lifecycle}, other ticks={extra_other}"
    );
    let mut sdk_frames = Allocations::default();
    game().__measure_offscreen(WARM, SAMPLES, turn, |adapter, drive| {
        println!("SDK device={adapter}");
        let (result, measured) = count(drive);
        sdk_frames = measured;
        result
    })?;
    let engine_frames = frame_totals(drops)?;
    println!("submitted_frames=120 sdk={sdk_frames:?} engine={engine_frames:?}");
    Ok(())
}
