//! Pictures of a land while its pages come and its levels change.
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use thrum_core::{
    WorldEpoch,
    sim::{SnapshotId, WorldAdvance, WorldPublication},
};
use thrum_land::{Heights, Land, Noise, Number, Soil};
use thrum_land_gpu::{Feed, Ground, MadeSoil, Pictures, Shown, SoilLook};
use thrum_render::{
    contribution::SceneContribution as _,
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameConfig, FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource},
    synthetic::{FrameLighting, PhotometricEnvironment, SyntheticScene, SyntheticView},
};

const PAGE: SourceTick = SourceTick {
    epoch: 1,
    tick: 0,
    timeline: 1,
};
/// Nothing but a hole is green.
const LIGHT: FrameLighting = FrameLighting::Photometric(PhotometricEnvironment {
    toward_sun: [0.5, 0.7, 0.5],
    sun_lux: 60_000.0,
    sun_colour: [1.0; 3],
    ambient_lux: [9_000.0; 3],
    background_radiance: [0.0, 30_000.0, 0.0],
});

/// A world in which nothing happens.
struct Still;
impl FrameWorld for Still {
    type Page = SourceTick;
    fn source(&self) -> SourceTick {
        PAGE
    }
    fn has_current_page(&self) -> bool {
        true
    }
    fn is_threaded(&self) -> bool {
        false
    }
    fn advance(&mut self, _: Duration) -> Result<WorldAdvance, FrameError> {
        Ok(WorldAdvance {
            tick: 0,
            overload: None,
            completed_ticks: 0,
            queued_ticks: 0,
            projected_changes: 0,
            projection_lost_ticks: 0,
            skipped_publications: 0,
            // So that a frame is drawn all the same.
            recovered_publication: true,
            tick_cpu: Duration::ZERO,
        })
    }
    fn publication(&mut self) -> Result<WorldPublication<Self::Page>, FrameError> {
        Ok(WorldPublication {
            id: SnapshotId {
                epoch: WorldEpoch(1),
                tick: 0,
            },
            timeline: 1,
            page: PAGE,
        })
    }
    fn presentation_alpha_at(&self, _: Duration) -> f32 {
        1.0
    }
    fn display_phase_at(&self, _: Duration) -> f32 {
        1.0
    }
    fn is_interpolating(&self) -> bool {
        false
    }
    fn tick_due_time(&self) -> Option<Duration> {
        None
    }
}

/// Whatever camera and Sun the test holds.
type Held = Arc<Mutex<(SyntheticView, FrameLighting)>>;
struct Camera(Held);
impl SceneSource<SourceTick> for Camera {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |_| {})
    }
    fn frame(
        &self,
        _: SourceTick,
        _: f32,
        _: [u32; 2],
        _: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        let (view, lighting) = *self.0.lock().expect("camera");
        Ok(SceneFrame { view, lighting })
    }
}

pub(crate) struct Stage {
    host: FrameHost<Still, Camera>,
    camera: Held,
    pub(crate) feed: Feed,
    extent: [u32; 2],
    frames: u32,
}

/// A thousand metres of hills, of a soil that lies everywhere and one that lies where it is steep.
fn land(seed: u32) -> Arc<Land> {
    let n = Number::literal;
    let height = move |x: Number, z: Number| {
        let noise = Noise::new(seed);
        noise.hills(x, z, n(190.0)) * n(34.0) + noise.hills(z, x, n(23.0)) * n(1.8)
    };
    let steep = Soil {
        steep: Some([n(0.35), n(0.6)]),
        ..Soil::default()
    };
    let land = Land::new(
        [1_024; 2],
        n(1.0),
        [n(-512.0); 2],
        Heights::Rule(Box::new(height)),
        vec![Soil::default(), steep],
    );
    Arc::new(land.expect("land"))
}

pub(crate) fn soil(pictures: Pictures, colour: [f32; 3]) -> SoilLook {
    SoilLook {
        pictures,
        covers: 2.5,
        colour,
        far_colour: colour,
        roughness: 0.9,
        metal: 0.0,
        cliff: false,
        grass: None,
    }
}

impl Stage {
    fn new(test: &str, extent: [u32; 2], soils: [SoilLook; 2]) -> Option<Self> {
        let shown = Shown {
            land: land(9),
            soils: soils.into(),
        };
        Self::of(test, extent, shown)
    }

    pub(crate) fn of(test: &str, extent: [u32; 2], shown: Shown) -> Option<Self> {
        let opened = thrum_test_support::open(
            test,
            Some(wgpu::Backend::Metal),
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction::default(),
        )?;
        let feed = Feed::default();
        feed.show(Some(shown));
        let mut scene = SyntheticScene::grid(1).expect("scene");
        scene.sun_shadows = true;
        scene.instances[0].deactivate();
        let camera = Arc::new(Mutex::new((scene.view, LIGHT)));
        let config = FrameConfig {
            render_extent: extent,
            surface: None,
        };
        let mut host = pollster::block_on(FrameHost::new(
            &opened.capabilities,
            &opened.queue,
            config,
            Still,
            Camera(Arc::clone(&camera)),
            scene,
            1.0 / 12_000.0,
        ))
        .expect("host");
        host.set_scene_contribution(Box::new(Ground::new(feed.clone())))
            .expect("ground");
        Some(Self {
            host,
            camera,
            feed,
            extent,
            frames: 0,
        })
    }

    /// Light it by this from the next picture on.
    pub(crate) fn light(&mut self, light: FrameLighting) {
        self.camera.lock().expect("camera").1 = light;
    }

    /// Have the picture give way: so many hundredths of the blades from the next picture on. A
    /// capture takes no control that was set since the last frame, so the ground begins with it.
    pub(crate) fn blades(&mut self, share: u32) {
        let mut ground = Ground::new(self.feed.clone());
        let steps = ground.quality_knobs()[0].governor_steps;
        assert!(steps.expect("steps").contains(&share));
        ground.set_quality_knob("grass", share).expect("a share");
        ground.commit_quality_knobs();
        self.host
            .set_scene_contribution(Box::new(ground))
            .expect("ground");
    }

    fn look(&self, eye: [f32; 3], target: [f32; 3]) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a picture is a few hundred wide"
        )]
        let shape = self.extent[0] as f32 / self.extent[1] as f32;
        self.camera.lock().expect("camera").0 =
            SyntheticView::perspective(eye, target, [0.0, 1.0, 0.0], 0.9, shape, 0.1, 4_000.0)
                .expect("camera");
    }

    pub(crate) fn picture(&mut self, eye: [f32; 3], target: [f32; 3]) -> Vec<u8> {
        self.look(eye, target);
        self.host.capture_pixels().expect("picture")
    }

    /// Draw a frame as a game does. What it kept from the last one it keeps for the next, and a
    /// picture is made with that but leaves nothing kept itself.
    fn frame(&mut self) {
        self.frames += 1;
        let now = Duration::from_millis(16) * self.frames;
        assert!(self.host.drive(now, None).expect("frame").submitted);
        while self.host.pending_frames() > 0 {
            self.host.poll_completed().expect("frame");
        }
    }
}

fn green(picture: &[u8]) -> usize {
    let pixels = picture.as_chunks::<4>().0.iter();
    pixels
        .filter(|pixel| pixel[1] > pixel[0].saturating_add(24))
        .count()
}

/// Pixels that no light and no soil here can make so dark.
fn black(picture: &[u8]) -> usize {
    let pixels = picture.as_chunks::<4>().0.iter();
    pixels
        .filter(|pixel| pixel[..3].iter().all(|channel| *channel < 12))
        .count()
}

/// How many pixels of two pictures are farther apart than this, of 255.
pub(crate) fn changed(before: &[u8], after: &[u8], by: u8) -> usize {
    let pairs = before
        .as_chunks::<4>()
        .0
        .iter()
        .zip(after.as_chunks::<4>().0);
    pairs
        .filter(|(a, b)| a[..3].iter().zip(&b[..3]).any(|(a, b)| a.abs_diff(*b) > by))
        .count()
}

#[test]
fn ground_that_comes_late_has_no_hole() {
    let red = soil(Pictures::None, [0.55, 0.10, 0.08]);
    let blue = soil(Pictures::None, [0.40, 0.08, 0.30]);
    let Some(mut stage) = Stage::new("late ground", [320, 200], [red, blue]) else {
        return;
    };
    // The test can tell a hole when it sees one.
    let sky = stage.picture([0.0, 90.0, 0.0], [0.0, 190.0, -60.0]);
    assert!(green(&sky) > 60_000, "{} of 64,000 pixels", green(&sky));
    // One page in ten never comes, and the rest are still coming while it flies on.
    stage.feed.withhold(Some(10));
    let mut late = Vec::new();
    let view = |step: u8| {
        let z = 200.0 - 18.0 * f32::from(step);
        ([20.0, 75.0, z], [10.0, 0.0, z - 60.0])
    };
    for step in 0..20 {
        let (eye, target) = view(step);
        late = stage.picture(eye, target);
        assert_eq!(green(&late), 0, "holes at step {step}");
        assert_eq!(black(&late), 0, "pages not painted yet at step {step}");
    }
    stage.feed.withhold(None);
    stage.feed.wait(true);
    let (eye, target) = view(19);
    let whole = stage.picture(eye, target);
    assert_eq!(green(&whole), 0);
    assert!(changed(&late, &whole, 3) > 50, "some of it was late");
}

#[test]
fn a_change_of_level_does_not_show() {
    let grass = soil(Pictures::Made(MadeSoil::Grass), [1.0; 3]);
    let rock = soil(Pictures::Made(MadeSoil::Rock), [1.0; 3]);
    let Some(mut stage) = Stage::new("ground levels", [960, 540], [grass, rock]) else {
        return;
    };
    stage.feed.wait(true);
    let (eye, target) = ([0.0, 70.0, 0.0], [0.0, 10.0, -140.0]);
    let mut worst = 0;
    let mut before = Vec::new();
    // The camera stays, and the ground is chosen for somebody who runs past every ring's end.
    for step in 0_u8..30 {
        stage.feed.stand(Some([0.0, 30.0 - 0.6 * f32::from(step)]));
        let picture = stage.picture(eye, target);
        if step > 0 {
            worst = worst.max(changed(&before, &picture, 12));
        }
        before = picture;
    }
    println!("at most {worst} pixels of 518,400 changed in six tenths of a metre");
    assert!(worst <= 100, "{worst} pixels");
    // Yet the ground it ends with is not the ground it began with.
    stage.feed.stand(Some([0.0, 330.0]));
    assert!(changed(&before, &stage.picture(eye, target), 12) > 1_000);
}

#[test]
fn the_ground_keeps_no_shade_from_where_it_lay_before() {
    let grass = soil(Pictures::Made(MadeSoil::Grass), [1.0; 3]);
    let rock = soil(Pictures::Made(MadeSoil::Rock), [1.0; 3]);
    let open = || {
        let mut stage = Stage::new("ground shade", [640, 360], [grass.clone(), rock.clone()])?;
        stage.feed.wait(true);
        // Eleven degrees up, so the hills shade one another and their own far sides.
        let low = PhotometricEnvironment {
            toward_sun: [0.8, 0.2, 0.55],
            sun_lux: 60_000.0,
            sun_colour: [1.0; 3],
            ambient_lux: [9_000.0; 3],
            background_radiance: [0.0, 30_000.0, 0.0],
        };
        stage.light(FrameLighting::Photometric(low));
        Some(stage)
    };
    let (Some(mut lived), Some(mut fresh)) = (open(), open()) else {
        return;
    };
    // The camera stays, so its maps stay too while the ends of the rings go by under them.
    let (eye, target) = ([0.0, 70.0, 0.0], [0.0, 10.0, -140.0]);
    lived.look(eye, target);
    for step in 0_u8..40 {
        lived.feed.stand(Some([0.0, 30.0 - 2.0 * f32::from(step)]));
        lived.frame();
    }
    fresh.feed.stand(Some([0.0, -48.0]));
    let old = changed(&lived.picture(eye, target), &fresh.picture(eye, target), 12);
    assert!(old <= 40, "{old} pixels of 230,400 after a walk");
}
