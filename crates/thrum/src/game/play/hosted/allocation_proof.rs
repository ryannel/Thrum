#[cfg(target_os = "macos")]
use std::time::Duration;

#[cfg(target_os = "macos")]
use thrum_app::offscreen::Offscreen;
#[cfg(target_os = "macos")]
use thrum_render::capabilities::{DeviceRecipe, OpenedDevice};
#[cfg(target_os = "macos")]
use thrum_test_support::allocations::{CountingAllocator, count};

#[cfg(target_os = "macos")]
use super::{Assets, Hosted, Picture, SpriteView, rectangle};
#[cfg(target_os = "macos")]
use crate::{TestGame, prelude::*};

#[cfg(target_os = "macos")]
#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[cfg(target_os = "macos")]
fn engine_tick(game: &mut TestGame) {
    game.history
        .step(
            &mut game.runtime,
            &mut game.authority,
            &mut game.candidate,
            &game.inputs,
        )
        .expect("engine fixture tick");
    game.candidate.end_motion();
    game.authority.events.collect(&mut game.candidate.events);
}

#[cfg(target_os = "macos")]
#[derive(Component)]
struct Hazard(Num);

#[cfg(target_os = "macos")]
fn rockfall_fixture(scene: &mut Scene) {
    scene.background(Color::NIGHT);
    scene.camera(Camera2d::exactly(24.0, 18.0));
    scene.players().spawn(|| {
        (
            Transform2d::at(0, -7),
            Shape2d::triangle(1.4).color(Color::rgb(0.25, 0.9, 0.83)),
        )
    });
    scene.rules((drop_hazards.every(seconds(0.4)), fall));
}

#[cfg(target_os = "macos")]
fn drop_hazards(mut entities: Entities<'_>, mut random: Random) {
    let x = random.between(num(-11.0), num(11.0));
    let speed = random.between(num(4.0), num(8.0));
    entities.spawn((
        Hazard(speed),
        Transform2d::at(x, 8),
        Shape2d::circle(0.75).color(Color::rgb(0.86, 0.37, 0.26)),
    ));
}

#[cfg(target_os = "macos")]
fn fall(
    mut hazards: Query<'_, (Entity, &Hazard, &mut Transform2d)>,
    mut entities: Entities<'_>,
    tick: Tick,
) {
    for (hazard, speed, at) in &mut hazards {
        at.position.y -= speed.0 * tick.dt();
        if at.position.y < -10 {
            entities.despawn(hazard);
        }
    }
}

#[cfg(target_os = "macos")]
fn warmed_game() -> Result<TestGame> {
    let mut game = Game::new("Rockfall allocation comparison")
        .scene(rockfall_fixture)
        .test()?;
    game.step_ticks(90)?;
    Ok(game)
}

#[cfg(target_os = "macos")]
struct DirectSource {
    sdk: super::Source,
    overlay: Picture,
}

#[cfg(target_os = "macos")]
impl super::SceneSource<std::sync::Arc<super::PublicationPage>> for DirectSource {
    fn extract(
        &self,
        extractor: &mut super::RenderExtractor,
        page: &std::sync::Arc<super::PublicationPage>,
    ) -> super::ExtractReport {
        self.sdk.extract(extractor, page)
    }

    fn frame(
        &self,
        source: super::SourceTick,
        alpha: f32,
        extent: [u32; 2],
        lighting: Option<super::FrameLighting>,
    ) -> std::result::Result<super::SceneFrame, super::FrameError> {
        self.sdk.frame(source, alpha, extent, lighting)
    }

    fn extract_sprites(
        &self,
        sink: &mut super::SpriteSink<'_>,
        page: &std::sync::Arc<super::PublicationPage>,
    ) {
        self.sdk.extract_sprites(sink, page);
    }

    fn sprites(
        &self,
        _: super::SourceTick,
        _: f32,
        extent: [u32; 2],
    ) -> std::result::Result<super::SpriteFrame<'_>, super::FrameError> {
        assert_eq!(extent, [480, 360]);
        Ok(super::SpriteFrame {
            view: self.overlay.view,
            rows: &self.overlay.rows,
        })
    }
}

#[cfg(target_os = "macos")]
struct Direct(Hosted);

#[cfg(target_os = "macos")]
impl thrum_app::Game for Direct {
    type World = super::World;
    type Scene = DirectSource;
    type Edits = super::ScreenEdits;
    type Readback = ();

    async fn prepare<'a>(
        &'a mut self,
        gpu: super::Gpu<'a>,
        _: Box<dyn Fn() + Send>,
    ) -> std::result::Result<super::Prepared<Self::World, Self::Scene>, super::GameError> {
        self.0
            .prepare_scene(gpu, |sdk| DirectSource {
                sdk,
                overlay: Picture {
                    view: SpriteView {
                        centre: [0.0; 2],
                        pixels_per_unit: 20.0,
                    },
                    rows: vec![rectangle([0.0; 2], [24.0, 18.0], Color::NIGHT, i32::MIN)],
                    changes: Vec::new(),
                },
            })
            .await
    }

    fn controls(&self) -> &super::Controls {
        self.0.controls()
    }
    fn controls_mut(&mut self) -> &mut super::Controls {
        self.0.controls_mut()
    }
    fn take_edits(&mut self) -> (Self::Edits, Option<bool>) {
        (super::ScreenEdits, None)
    }
    fn replay(&self) -> Self::Edits {
        super::ScreenEdits
    }
    fn apply(
        _: &mut super::FrameHost<Self::World, Self::Scene>,
        _: Self::Edits,
    ) -> std::result::Result<(), super::GameError> {
        Ok(())
    }
    fn readback(_: &super::FrameHost<Self::World, Self::Scene>) {}
    fn observe(&mut self, (): ()) {}
}

#[cfg(target_os = "macos")]
fn measure_frames<G: thrum_app::Game<World = super::World>>(
    host: &mut Offscreen<G>,
) -> std::result::Result<thrum_test_support::allocations::Allocations, Box<dyn std::error::Error>> {
    let interval = Duration::from_nanos(16_666_667);
    for frame in 1..=60 {
        host.step_at(interval * frame)?;
        super::super::mac::wait_frames(host)?;
    }
    let (frames, allocations) = count(|| {
        (61..=180).try_fold(0, |count, frame| {
            let report = host.step_at(interval * frame)?;
            super::super::mac::wait_frames(host)?;
            Ok::<_, Box<dyn std::error::Error>>(count + usize::from(report.submitted))
        })
    });
    assert_eq!(frames?, 120);
    Ok(allocations)
}

#[cfg(target_os = "macos")]
#[test]
#[ignore = "requires an Apple Metal device"]
fn rockfall_tick_and_frame_allocations() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut sdk = warmed_game()?;
    let mut engine = warmed_game()?;
    let (tick, sdk_ticks) = count(|| sdk.step_ticks(120));
    tick?;
    let ((), engine_ticks) = count(|| {
        for _ in 0..120 {
            engine_tick(&mut engine);
        }
    });
    assert_eq!(sdk.digest(), engine.digest());

    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    let OpenedDevice {
        device,
        queue,
        capabilities,
        ..
    } = pollster::block_on(DeviceRecipe::default().open(&instance, None))?;
    let extent = [480, 360];
    let mut sdk = Offscreen::new(
        Hosted::new(warmed_game()?, Assets::default(), None),
        &device,
        &capabilities,
        &queue,
        extent,
    )?;
    let mut engine = Offscreen::new(
        Direct(Hosted::new(warmed_game()?, Assets::default(), None)),
        &device,
        &capabilities,
        &queue,
        extent,
    )?;
    let sdk_frames = measure_frames(&mut sdk)?;
    let engine_frames = measure_frames(&mut engine)?;
    assert_eq!(
        sdk.host().world().witness()["game_tick"],
        engine.host().world().witness()["game_tick"],
    );
    println!("device={}", capabilities.adapter().name);
    println!("ticks=120 sdk={sdk_ticks:?} engine={engine_ticks:?}");
    println!("submitted_frames=120 sdk={sdk_frames:?} engine={engine_frames:?}");
    Ok(())
}
