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
    abi::MaterialRecord,
    atmosphere::AtmosphereFrame,
    capabilities::{DeviceCapabilities, GlobalIlluminationRequest, HardwareRequest, RayProvider},
    contribution::{
        SceneContribution as _, SceneContributions, SecondaryViewRequest, ViewAir, ViewClipPlane,
    },
    extract::{ExtractReport, RenderExtractor, RenderRow, SourceTick},
    runtime::{FrameConfig, FrameError, FrameHost, FrameWorld, SceneFrame, SceneSource},
    synthetic::{FrameLighting, PhotometricEnvironment, SyntheticScene, SyntheticView},
};

use crate::beside::Beside;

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

/// Whatever camera and Sun the test holds, and what stands on the ground.
type Held = Arc<Mutex<(SyntheticView, FrameLighting)>>;
struct Camera(Held, Vec<RenderRow>);
impl SceneSource<SourceTick> for Camera {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        into.extract(*page, [0.0; 3], |rows| {
            for row in &self.1 {
                rows.push_row(*row);
            }
        })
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

/// So many metres of hills, of a soil that lies everywhere and one that lies where it is steep.
fn land(across: u16) -> Arc<Land> {
    let n = Number::literal;
    let height = move |x: Number, z: Number| {
        const HILLS: Noise = Noise::new(9);
        HILLS.hills(x, z, n(190.0)) * n(34.0) + HILLS.hills(z, x, n(23.0)) * n(1.8)
    };
    let steep = Soil {
        steep: Some([n(0.35), n(0.6)]),
        ..Soil::default()
    };
    let land = Land::new(
        [i32::from(across); 2],
        n(1.0),
        [n(f32::from(across) * -0.5); 2],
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
            land: land(1_024),
            soils: soils.into(),
        };
        Self::of(test, extent, shown)
    }

    pub(crate) fn of(test: &str, extent: [u32; 2], shown: Shown) -> Option<Self> {
        Self::among(test, extent, shown, Vec::new())
    }

    /// With these cubes on the ground.
    pub(crate) fn among(
        test: &str,
        extent: [u32; 2],
        shown: Shown,
        rows: Vec<RenderRow>,
    ) -> Option<Self> {
        let opened = thrum_test_support::open(
            test,
            Some(wgpu::Backend::Metal),
            thrum_test_support::Profile::Portable,
            &thrum_test_support::Restriction::default(),
        )?;
        let device = (&opened.capabilities, &opened.queue);
        let bounce = GlobalIlluminationRequest::Off;
        Some(Self::on(device, extent, shown, bounce, LIGHT, rows))
    }

    fn on(
        (capabilities, queue): (&DeviceCapabilities, &wgpu::Queue),
        extent: [u32; 2],
        shown: Shown,
        bounce: GlobalIlluminationRequest,
        light: FrameLighting,
        rows: Vec<RenderRow>,
    ) -> Self {
        let feed = Feed::default();
        feed.show(Some(shown));
        let slots = u32::try_from(rows.len()).expect("few").max(1);
        let mut scene = SyntheticScene::grid(slots).expect("scene");
        scene.sun_shadows = true;
        scene.global_illumination = bounce;
        scene.materials[0] = MaterialRecord {
            base_rgba: [0.8, 0.8, 0.8, 1.0],
            ..MaterialRecord::default()
        };
        for instance in &mut scene.instances {
            instance.deactivate();
        }
        let camera = Arc::new(Mutex::new((scene.view, light)));
        let config = FrameConfig {
            render_extent: extent,
            surface: None,
        };
        let mut host = pollster::block_on(FrameHost::new(
            capabilities,
            queue,
            config,
            Still,
            Camera(Arc::clone(&camera), rows),
            scene,
            1.0 / 12_000.0,
        ))
        .expect("host");
        host.set_scene_contribution(Box::new(Ground::new(feed.clone())))
            .expect("ground");
        Self {
            host,
            camera,
            feed,
            extent,
            frames: 0,
        }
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

    /// Draw a frame as a game does. What it kept from the last one it keeps for the next. A
    /// [picture](Self::picture) reads and leaves nothing kept.
    fn frame(&mut self) {
        self.frames += 1;
        let now = Duration::from_millis(16) * self.frames;
        assert!(self.host.drive(now, None).expect("frame").submitted);
        while self.host.pending_frames() > 0 {
            self.host.poll_completed().expect("frame");
        }
    }

    /// The next frame, as a player sees it.
    fn shown(&mut self) -> Vec<u8> {
        self.host.enable_submitted_capture(1).expect("tap");
        self.frame();
        let image = thrum_test_support::wait::until("the frame", Duration::from_secs(5), || {
            self.host.poll_completed().expect("frame");
            self.host.try_submitted_image().expect("image")
        });
        self.host.disable_submitted_capture();
        image.rgba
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

/// How high the ground is at the origin.
fn middle() -> f32 {
    f32::from_bits(land(2).height(1, 1).to_bits())
}

/// Four walls that stand deep in the hills and a roof, round the origin. The hills are the floor.
fn hut() -> Vec<RenderRow> {
    let parts = [
        ([0.0, 6.2, 0.0], [4.2, 0.2, 4.2]),
        ([0.0, 0.0, -4.0], [4.2, 6.1, 0.2]),
        ([0.0, 0.0, 4.0], [4.2, 6.1, 0.2]),
        ([-4.0, 0.0, 0.0], [0.2, 6.1, 4.2]),
        ([4.0, 0.0, 0.0], [0.2, 6.1, 4.2]),
    ];
    let ground = f64::from(middle());
    let row = |(([x, y, z], half), slot): (([f64; 3], [f32; 3]), u32)| {
        RenderRow::new(slot, 1, u128::from(slot) + 1, [x, y + ground, z], 0)
            .with_turn([0.0, 0.0, 0.0, 1.0], half)
    };
    parts.into_iter().zip(0..).map(row).collect()
}

/// The hills stop the light that comes from below, for the hardware's rays and for a shader's.
#[test]
fn a_hut_whose_floor_is_the_hills_is_dark() {
    let name = "a hut on the hills";
    let Some(gpu) = thrum_test_support::gpu(name, Some(wgpu::Backend::Metal)) else {
        return;
    };
    let ground = middle();
    let noon = AtmosphereFrame::new([0.2, 0.95, 0.2], 100_000.0, [1.0; 3], ground + 2.0, 1);
    let noon = FrameLighting::Atmosphere(noon.expect("a day"));
    let hardware = HardwareRequest::parse("ray-query").expect("ray queries");
    for (rays, recipe, requests) in [
        (RayProvider::Compute, "portable", &[][..]),
        (RayProvider::Hardware, "apple-tile", &hardware),
    ] {
        let restriction = thrum_test_support::Restriction::default();
        let profile = thrum_test_support::Profile::Portable;
        let opened = gpu
            .fresh_adapter()
            .device_with_hardware(profile, &restriction, 1, requests);
        let Ok((_, queue, capabilities)) = opened else {
            thrum_test_support::skip(name, "this device's hardware traces no rays");
            continue;
        };
        let capabilities = capabilities.with_recipe_override(recipe).expect("recipe");
        let clay = soil(Pictures::None, [0.6, 0.6, 0.6]);
        let shown = Shown {
            land: land(128),
            soils: [clay.clone(), clay].into(),
        };
        let mut stage = Stage::on(
            (&capabilities, &queue),
            [160, 90],
            shown,
            GlobalIlluminationRequest::Probes { reach: 2.0 },
            noon,
            hut(),
        );
        let traced = stage.host.global_illumination_selection().ray_provider;
        assert_eq!(traced, Some(rays));
        stage.feed.wait(true);
        let at = |[x, y, z]: [f32; 3]| [x, ground + y, z];
        let mean = |picture: &[u8]| {
            let pixels = picture.as_chunks::<4>().0;
            let sum: usize = pixels.iter().map(|pixel| usize::from(pixel[0])).sum();
            sum / pixels.len()
        };
        let inside = mean(&stage.picture(at([3.0, 4.0, 3.0]), at([-3.0, 3.0, -3.0])));
        let outside = mean(&stage.picture(at([0.0, 30.0, 30.0]), at([0.0, 0.0, 0.0])));
        println!("{rays:?}: inside {inside} of 255, outside {outside}");
        assert!(outside > 60 && inside < 6, "{rays:?}: {inside}, {outside}");
    }
}

/// Two stages of the same ground under a Sun eleven degrees up, so that the hills shade one another
/// and their own far sides: one to live, and one to open where the first ends up.
fn low_sun(test: &str) -> Option<[Stage; 2]> {
    let soils = [MadeSoil::Grass, MadeSoil::Rock].map(|made| soil(Pictures::Made(made), [1.0; 3]));
    let open = || {
        let mut stage = Stage::new(test, [640, 360], soils.clone())?;
        stage.feed.wait(true);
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
    Some([open()?, open()?])
}

/// The camera stays, so its maps stay too while the ends of the ground's rings go by under them.
const STAYS: ([f32; 3], [f32; 3]) = ([0.0, 70.0, 0.0], [0.0, 10.0, -140.0]);

#[test]
fn the_ground_keeps_no_shade_from_where_it_lay_before() {
    let Some([mut lived, mut fresh]) = low_sun("ground shade") else {
        return;
    };
    let (eye, target) = STAYS;
    lived.look(eye, target);
    for step in 0_u8..40 {
        lived.feed.stand(Some([0.0, 30.0 - 2.0 * f32::from(step)]));
        lived.frame();
    }
    fresh.feed.stand(Some([0.0, -48.0]));
    fresh.look(eye, target);
    let old = changed(&lived.shown(), &fresh.shown(), 12);
    assert!(old <= 40, "{old} pixels of 230,400 after a walk");
}

/// A capture draws into the Sun's maps too, and the ground then takes itself for drawn. Each of
/// these steps is too short for a far map to be drawn again, but together they are a long walk.
#[test]
fn a_walk_that_only_captures_saw_leaves_no_shade_behind() {
    const STEPS: u8 = 100;
    let Some([mut lived, mut fresh]) = low_sun("captured ground shade") else {
        return;
    };
    let (eye, target) = STAYS;
    lived.look(eye, target);
    for _ in 0..4 {
        lived.feed.stand(Some([0.0, 30.0]));
        lived.frame();
    }
    for step in 1..=STEPS {
        lived.feed.stand(Some([0.0, 30.0 - 0.5 * f32::from(step)]));
        lived.host.render_once().expect("capture");
    }
    fresh.feed.stand(Some([0.0, 30.0 - 0.5 * f32::from(STEPS)]));
    fresh.look(eye, target);
    let old = changed(&lived.shown(), &fresh.shown(), 12);
    assert!(old <= 20, "{old} pixels of 230,400 after a walk");
}

#[test]
fn a_view_beside_the_picture_has_the_ground_above_its_plane() {
    let grass = soil(Pictures::Made(MadeSoil::Grass), [1.0; 3]);
    let rock = soil(Pictures::Made(MadeSoil::Rock), [1.0; 3]);
    let Some(mut stage) = Stage::new("ground beside", [480, 270], [grass, rock]) else {
        return;
    };
    stage.feed.wait(true);
    let beside = Beside::default();
    let asked = Arc::clone(&beside.asked);
    let ground = Ground::new(stage.feed.clone());
    let both = SceneContributions::new(vec![Box::new(ground), Box::new(beside)]);
    stage
        .host
        .set_scene_contribution(Box::new(both))
        .expect("both");
    let (eye, target) = ([0.0, 70.0, 0.0], [0.0, 10.0, -140.0]);
    let whole = stage.picture(eye, target);
    let mut through = |plane: Option<ViewClipPlane>| {
        let camera = stage.camera.lock().expect("camera").0;
        let request = SecondaryViewRequest::new(&camera, stage.extent, plane, ViewAir::Camera);
        *asked.lock().expect("asked") = Some(request.expect("a view"));
        stage.picture(eye, target)
    };
    // The same camera sees the same ground there, with its soils and its light. Nothing is behind
    // it in such a view, and what is not covered is black.
    let same = through(None);
    let other = changed(&whole, &same, 24);
    println!("{} pixels of sky, {other} of 129,600 differ", green(&whole));
    assert!(black(&whole) == 0 && green(&whole) < 60_000);
    assert!(black(&same).abs_diff(green(&whole)) < 400);
    assert!(other < green(&whole) + 3_000, "{other} pixels");
    // Above a level plane there is less of it, and some.
    let above = through(ViewClipPlane::new([0.0, 1.0, 0.0, -6.0]).ok());
    let left = black(&above);
    assert!(left > black(&same) + 5_000 && left < 120_000, "{left}");
}
