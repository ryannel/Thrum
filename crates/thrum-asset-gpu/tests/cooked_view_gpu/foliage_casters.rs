//! VEGETATION WP2.3: Sun casters are selected per cascade, not by camera visibility, and the
//! admitted wind displacement keeps a bent tip and its shadow at the camera and caster edges.
//! VEGETATION WP21: a tree beside the eye keeps casting while the eye steps through the plane of
//! its pivot in 2 cm steps and while the camera turns in place.
//!
//! Each pose renders the same planted rock through the production `Batch::stage` and Sun caster
//! draw three ways: normal selection, culling bypassed, and no plant. Normal selection must
//! reproduce the bypassed image, and the bypassed image must differ from the bare ground, so the
//! witness is visible.
//!
//! Each way keeps one host, and only the camera, the Sun and the live wind move between poses, as
//! they do in a game. A search over the plant's distance therefore moves the eye, not the plant.

thrum_test_support::macos_gpu_test! {
fn wind_expanded_selection_keeps_off_screen_shadows_and_edge_tips() {
use super::support::World;
use std::path::Path;
use std::sync::{Arc, Mutex};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedStats, DetailThresholds, Drawn, FoliageBatch,
    FoliageCulling, FoliageDetailBand, FoliageDraws, FoliageInstance, FoliageWind, MeshPlacement,
    await_drawn,
};
use thrum_render::{
    capabilities::DeviceCapabilities,
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{FrameLighting, PhotometricEnvironment, SyntheticScene, SyntheticView},
};

const SIDE: u32 = 96;

/// The view and Sun direction the next frame draws.
type Look = Arc<Mutex<(SyntheticView, [f64; 3])>>;

struct Lit(Look);
impl SceneSource<SourceTick> for Lit {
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
        let (view, toward_sun) = *self.0.lock().expect("look");
        Ok(SceneFrame {
            view,
            lighting: FrameLighting::Photometric(PhotometricEnvironment {
                toward_sun,
                sun_lux: 2_500.0,
                sun_colour: [1.0; 3],
                ambient_lux: [180.0; 3],
                background_radiance: [0.1; 3],
            }),
        })
    }
}

/// Where the fixed plant stands, on the ground.
#[derive(Clone, Copy)]
struct Plant {
    root: [f32; 3],
    scale: f32,
}

#[derive(Clone, Copy)]
struct Pose {
    name: &'static str,
    /// The plant's distance along world X from the eye.
    offset: f32,
    eye: [f32; 3],
    target: [f32; 3],
    toward_sun: [f64; 3],
}

impl Pose {
    fn view(&self) -> SyntheticView {
        SyntheticView::perspective(self.eye, self.target, [0.0, 1.0, 0.0], 0.92, 1.0, 0.1, 400.0)
            .expect("camera")
    }
}

/// One way of drawing the scene: its host, and what a pose moves.
struct Arm {
    host: FrameHost<World, Lit>,
    look: Look,
    culling: FoliageCulling,
    wind: FoliageWind,
    stats: Arc<Mutex<CookedStats>>,
}

impl Arm {
    fn open(caps: &DeviceCapabilities, queue: &wgpu::Queue, culling: FoliageCulling) -> Self {
        let first = Pose {
            name: "opening",
            offset: 0.0,
            eye: [0.0, 1.0, 6.0],
            target: [0.0; 3],
            toward_sun: [0.0, 0.8, 0.6],
        };
        let view = first.view();
        let look = Arc::new(Mutex::new((view, first.toward_sun)));
        let mut scene = SyntheticScene::grid(1).expect("scene");
        scene.view = view;
        scene.sun_shadows = true;
        scene.instances[0].deactivate();
        let host = pollster::block_on(FrameHost::new(
            caps,
            queue,
            FrameConfig {
                render_extent: [SIDE; 2],
                surface: None,
            },
            World,
            Lit(Arc::clone(&look)),
            scene,
            // Lit white ground reads mid-grey and the shadowed ground near black.
            0.0008,
        ))
        .expect("host");
        Self {
            host,
            look,
            culling,
            wind: FoliageWind::new([0.0; 2]),
            stats: Arc::default(),
        }
    }

    /// Attach the ground and, unless this is the bare ground, one plant.
    fn plant(&mut self, plant: Option<Plant>) {
        let thresholds = DetailThresholds {
            full_px: 0.0,
            transition_high_px: 0.0,
            transition_low_px: 0.0,
            hysteresis_px: 0.0,
        };
        let mut placements = Vec::new();
        if let Some(plant) = plant {
            placements.push(
                MeshPlacement::new("meshes/rock", "textures/white")
                    .foliage(FoliageBatch {
                        // White: the whole rock is stem and tip, so the admitted bend is reached.
                        wind_mask: "textures/white".into(),
                        // The live wind replaces this one.
                        wind: [0.0; 2],
                        cutout: false,
                        instances: vec![FoliageInstance {
                            id: 0x23_0001,
                            root: plant.root,
                            scale: plant.scale,
                            yaw_degrees: 0.0,
                        }],
                    })
                    .foliage_detail(FoliageDetailBand::full(thresholds, 1.0, 0.5)),
            );
        }
        // The rock turned over and scaled 40 times: its flat base becomes a ground disc about 20 m
        // across with its top near y = 0, receiving the plant's shadow in every arm.
        placements.push(
            MeshPlacement::new("meshes/rock", "textures/white")
                .rotate_degrees([0.0, 0.0, 1.0], 180.0)
                .scale(40.0)
                .at([0.0, -33.0, 0.0]),
        );
        let store = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
        let mut config = CookedConfig::new(store, placements);
        config.draw_path = CookedDrawPath::Direct;
        config.foliage_wind = Some(self.wind.clone());
        config.foliage_culling = self.culling;
        let cooked = CookedAssets::new(config).expect("cooked");
        self.stats = cooked.stats();
        self.host.set_scene_contribution(Box::new(cooked)).expect("contribution");
        await_drawn(&mut self.host, &self.stats, Drawn::Any).expect("drawn");
        // Let the wind mask lease and the foliage pipeline settle before the first pose.
        for _ in 0..2 {
            self.host.capture_pixels().expect("frame");
        }
    }

    /// Move the camera, the Sun and the wind, and draw.
    fn draw(&mut self, pose: Pose, wind: [f32; 2]) -> (Vec<u8>, FoliageDraws) {
        *self.look.lock().expect("look") = (pose.view(), pose.toward_sun);
        self.wind.set(wind);
        let pixels = self.host.capture_pixels().expect("frame");
        let draws = self
            .stats
            .lock()
            .expect("stats")
            .foliage_draws
            .clone()
            .unwrap_or_default();
        (pixels, draws)
    }
}

fn differing(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(x, y)| x.iter().zip(y.iter()).any(|(p, q)| p.abs_diff(*q) > 6))
        .count()
}

fn dump(name: &str, pixels: &[u8]) {
    let Some(dir) = std::env::var_os("THRUM_FOLIAGE_CASTER_DUMP") else {
        return;
    };
    let mut ppm = format!("P6\n{SIDE} {SIDE}\n255\n").into_bytes();
    for px in pixels.as_chunks::<4>().0 {
        ppm.extend_from_slice(&px[..3]);
    }
    std::fs::write(Path::new(&dir).join(format!("{name}.ppm")), ppm).expect("dump");
}

let open = || {
    thrum_test_support::open(
        "foliage caster selection",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
};
// VEGETATION WP19: complementary tier dissolve, coarse impostor casting and terminal root-sink.
// It shares nothing with the caster poses, so it runs beside them on a device of its own.
let dissolve = std::thread::spawn(move || {
    if let Some(opened) = open() {
        super::tier_dissolve::prove(&opened.capabilities, &opened.device, &opened.queue);
    }
});
let Some(thrum_test_support::Opened { gpu, device, queue, .. }) = open() else {
    return;
};
let caps = DeviceCapabilities::capture(&gpu.adapter, &device, 1);
let low_sun = {
    let length = (1.0_f64 + 0.32 * 0.32).sqrt();
    [1.0 / length, 0.32 / length, 0.0]
};
let gale = [-12.0, 0.0];
let still = [0.0, 0.0];
let [mut normal, mut bypassed, mut bare] =
    [FoliageCulling::Enabled, FoliageCulling::Bypassed, FoliageCulling::Enabled]
        .map(|culling| Arm::open(&caps, &queue, culling));
bare.plant(None);
let mut report = Vec::new();
let mut check = |arms: [&mut Arm; 3], pose: Pose, wind: [f32; 2]| {
    let [(normal, normal_draws), (bypassed, _), (bare, _)] = arms.map(|arm| arm.draw(pose, wind));
    let tag = format!(
        "{}-x{:.2}-{}",
        pose.name,
        pose.offset,
        if wind[0].abs() + wind[1].abs() > 0.0 { "gale" } else { "still" }
    );
    dump(&format!("{tag}-normal"), &normal);
    dump(&format!("{tag}-bypassed"), &bypassed);
    dump(&format!("{tag}-bare"), &bare);
    let witness = differing(&bypassed, &bare);
    let mismatch = differing(&normal, &bypassed);
    let line = format!(
        "{tag}: witness {witness} px, normal-vs-bypassed {mismatch} px, main instances {}, sun draws {}",
        normal_draws.instances, normal_draws.sun
    );
    eprintln!("{line}");
    report.push(line);
    (witness, mismatch, normal_draws)
};

// A and C look straight down beside one large tree.
let tree = Plant { root: [8.5, 0.0, -0.5], scale: 2.5 };
normal.plant(Some(tree));
bypassed.plant(Some(tree));
let looking_down = |name, offset: f32| {
    let x = tree.root[0] - offset;
    Pose {
        name,
        offset,
        eye: [x, 9.0, 3.0],
        target: [x, 0.0, -0.5],
        toward_sun: low_sun,
    }
};

// A. A tree entirely outside the camera frustum casts a long low-Sun shadow across the
// visible ground. Camera-only caster selection drew no shadow here.
let (witness, mismatch, draws) =
    check([&mut normal, &mut bypassed, &mut bare], looking_down("off-screen-shadow", 10.5), still);
assert_eq!(draws.instances, 0, "the caster must be outside the camera frustum");
assert!(draws.sun > 0, "the off-screen plant must be drawn into the Sun cascades");
assert!(witness > 40, "its shadow must fall on visible ground");
assert_eq!(mismatch, 0, "normal selection must reproduce the bypassed shadow");

// C. Caster edge: the tree is off screen and its still-air shadow stops short of the visible
// ground; the gale bends the crown toward the frame and its shadow tip reaches it. The ground's own
// shadow has an edge in view, where four pixels decide together what is dark. A tree that stands
// elsewhere can tip one of them by 8 steps of 255, which is no shadow of the tree.
let arrived = |pixels: usize| pixels > 4;
let mut caster = None;
for step in 0..24 {
    let pose = looking_down("caster-edge-shadow", 11.0 + 0.25 * step as f32);
    let (rest, _, draws) = check([&mut normal, &mut bypassed, &mut bare], pose, still);
    assert_eq!(draws.instances, 0, "the caster-edge tree must be off screen");
    if arrived(rest) {
        continue;
    }
    let (bent, mismatch, _) = check([&mut normal, &mut bypassed, &mut bare], pose, gale);
    if arrived(bent) {
        assert_eq!(mismatch, 0, "normal selection must keep the bent tip's shadow");
        caster = Some(pose.offset);
        break;
    }
}
let caster = caster.expect("a distance whose rest shadow misses the view and whose bent shadow enters it");

// B and D stand a 1 m tree beside the eye.
let tree = Plant { root: [4.0, 0.0, 0.0], scale: 1.0 };
normal.plant(Some(tree));
bypassed.plant(Some(tree));

// B. Camera edge: the frame's right plane is the world plane through the eye along the view
// depth. Find the distance at which the rest crown is outside the frame and the gale-bent crown
// enters it.
let half = 0.46_f32;
let edge_pose = |offset: f32| {
    let x = tree.root[0] - offset;
    Pose {
        name: "camera-edge-tip",
        offset,
        eye: [x, 1.0, 6.0],
        target: [x - 6.0 * half.sin(), 1.0, 6.0 - 6.0 * half.cos()],
        toward_sun: [0.0, 0.8, 0.6],
    }
};
let mut edge = None;
for step in 0..14 {
    let pose = edge_pose(1.56 + 0.05 * step as f32);
    let (rest, _, _) = check([&mut normal, &mut bypassed, &mut bare], pose, still);
    if rest > 0 {
        continue;
    }
    let (bent, mismatch, _) = check([&mut normal, &mut bypassed, &mut bare], pose, gale);
    if bent > 0 {
        assert_eq!(mismatch, 0, "normal selection must keep the bent tip at the camera edge");
        edge = Some(pose.offset);
        break;
    }
}
let edge = edge.expect("a distance whose rest crown misses the frame and whose bent tip enters it");

// D. WP21: a tree 4 m beside an eye looking down at the ground ahead casts a low-Sun shadow
// across it. The eye steps forward about 2 cm at a time through the plane of the tree's pivot
// (its planar depth clip.w from 0.07 m to -0.03 m), then turns in place: the
// tree stays off screen, keeps casting at every pose, and its shadow moves only by the step.
let beside = |name, z: f32, yaw: f32| Pose {
    name,
    offset: tree.root[0],
    eye: [0.0, 1.0, z],
    target: [-3.0 * yaw.sin(), 0.0, z - 3.0 * yaw.cos()],
    toward_sun: {
        let length = (1.0_f64 + 0.32 * 0.32 + 0.9 * 0.9).sqrt();
        [1.0 / length, 0.32 / length, 0.9 / length]
    },
};
let mut casters = None;
let mut previous = None;
// The view axis is (0, -1, -3) / sqrt(10) and the pivot is 0.5 m below the eye, so the pivot's
// planar depth is (0.5 + 3 z) / sqrt(10) for an eye at z.
let eye_z = |depth: f32| (depth * 10_f32.sqrt() - 0.5) / 3.0;
for depth in [0.07_f32, 0.05, 0.03, 0.01, -0.01, -0.03] {
    let z = eye_z(depth);
    let pose = beside("wp21-step", z, 0.0);
    let (witness, mismatch, draws) = check([&mut normal, &mut bypassed, &mut bare], pose, still);
    eprintln!(
        "wp21 step: eye z {z:+.4} m, pivot planar depth {depth:+.2} m, Sun casters {}",
        draws.sun_casters
    );
    assert_eq!(draws.instances, 0, "z {z}: the tree must stay off screen");
    assert!(draws.sun > 0 && draws.sun_casters > 0, "z {z}: the tree stopped casting");
    assert_eq!(*casters.get_or_insert(draws.sun_casters), draws.sun_casters, "z {z}: caster count");
    assert!(witness > 40, "z {z}: its shadow must fall on visible ground");
    assert_eq!(mismatch, 0, "z {z}: normal selection must reproduce the bypassed shadow");
    // A 2 cm step moves the shadow a pixel or two; a dropped caster takes all of it.
    if let Some(last) = previous.replace(witness) {
        assert!(
            witness * 2 >= last && witness <= last * 2,
            "z {z}: the shadow jumped ({last} -> {witness} px)"
        );
    }
}
for yaw in [-0.15_f32, -0.3, -0.45] {
    let (witness, mismatch, draws) = check(
        [&mut normal, &mut bypassed, &mut bare],
        beside("wp21-turn", eye_z(0.03), yaw),
        still,
    );
    eprintln!("wp21 turn: yaw {yaw:+.2} rad, Sun casters {}", draws.sun_casters);
    assert_eq!(draws.instances, 0, "yaw {yaw}: the tree must stay off screen");
    assert_eq!(casters, Some(draws.sun_casters), "yaw {yaw}: the turn changed the casters");
    assert!(witness > 40, "yaw {yaw}: the shadow must stay in view");
    assert_eq!(mismatch, 0, "yaw {yaw}: normal selection must reproduce the bypassed shadow");
}

dissolve.join().expect("the tier dissolve beside these poses passes");

if let Some(dir) = std::env::var_os("THRUM_FOLIAGE_CASTER_DUMP") {
    report.push(format!("camera edge at {edge:.2} m, caster edge at {caster:.2} m"));
    std::fs::write(Path::new(&dir).join("report.txt"), report.join("\n") + "\n").expect("report");
}
}
}
