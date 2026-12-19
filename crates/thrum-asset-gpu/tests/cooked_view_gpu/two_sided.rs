//! VEGETATION WP9: a white two-triangle card with opposite smooth X slopes keeps both faces
//! lit as the view orbits through edge-on in both directions.
//!
//! Each foliage mode (opaque and cutout) is drawn through the production foliage pipelines and
//! the shared forward material, then matched point by point against rigid controls under the
//! same light: the front against the card drawn as an ordinary rigid mesh, the rear against the
//! same card with reversed winding and negated normals. A flat-normal foliage card isolates
//! coverage. `two_sided_trace` picks the tracked interior points and judges each trace.

use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};

use thrum_asset::{AssetStore, Profile};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedMaterial, Drawn, FoliageBatch,
    FoliageInstance, MeshPlacement, await_drawn,
};
use thrum_cook::{CookConfig, Cooker, Durability, Quality, demo};
use thrum_render::{
    capabilities::DeviceCapabilities,
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{FrameLighting, PhotometricEnvironment, SyntheticScene, SyntheticView},
};
use thrum_test_support::Scratch;

use super::support::World;
use super::two_sided_trace::{self as trace, Image, Sample};

const SIDE: u32 = 128;
const EXPOSURE: f32 = 0.0001;
const CENTRE: [f32; 3] = [0.0, 0.7, 0.0];
const RADIUS: f32 = 2.0;
const ELEVATION: f32 = 0.12;
/// The smooth vertex normal at the card's −X edge; the +X edge mirrors its X.
const SLOPE: [f32; 3] = [-0.680, 0.0, 0.733];

fn light() -> FrameLighting {
    let toward = [0.75_f64, 0.45, 0.30];
    let length = toward.iter().map(|x| x * x).sum::<f64>().sqrt();
    FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: toward.map(|x| x / length),
        sun_lux: 20_000.0,
        sun_colour: [1.0; 3],
        // A fixed diffuse sky, and a blue background that never reads as the white card.
        ambient_lux: [3_000.0; 3],
        background_radiance: [0.0, 0.0, 1_500.0],
    })
}

struct Orbit(Arc<Mutex<SyntheticView>>);
impl SceneSource<SourceTick> for Orbit {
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
        Ok(SceneFrame {
            view: *self.0.lock().expect("view"),
            lighting: light(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Arm {
    /// Foliage, opaque draw, smooth normals.
    Opaque,
    /// Foliage, cutout draw, smooth normals.
    Cutout,
    /// Foliage, opaque draw, flat +Z normals: coverage alone.
    Flat,
    /// Rigid mesh, smooth normals: the front control.
    RigidFront,
    /// Rigid mesh, reversed winding and negated normals: the rear control.
    RigidRear,
}

const ARMS: [Arm; 5] = [
    Arm::Opaque,
    Arm::Cutout,
    Arm::Flat,
    Arm::RigidFront,
    Arm::RigidRear,
];

/// An orbit pose: azimuth from +Z towards +X, in degrees.
fn eye(azimuth: f32) -> [f32; 3] {
    let (sin, cos) = azimuth.to_radians().sin_cos();
    let (rise, level) = ELEVATION.sin_cos();
    [
        CENTRE[0] + RADIUS * level * sin,
        CENTRE[1] + RADIUS * rise,
        CENTRE[2] + RADIUS * level * cos,
    ]
}

fn view(azimuth: f32) -> SyntheticView {
    SyntheticView::perspective(eye(azimuth), CENTRE, [0.0, 1.0, 0.0], 0.92, 1.0, 0.1, 100.0)
        .expect("camera")
}

/// Forward through edge-on at even degrees, then back at odd degrees, so the orbit passes both
/// ways and the two passes interleave to one-degree steps.
fn orbit() -> Vec<f32> {
    let forward = (-90..=90).map(|step| 2.0 * step as f32);
    let back = (-90..90).rev().map(|step| 2.0 * step as f32 + 1.0);
    forward.chain(back).collect()
}

fn card_world(point: trace::CardPoint) -> [f32; 3] {
    [point.s - 0.5, 0.2 + point.t, 0.0]
}

/// The uncorrected cosine: the interpolated smooth normal, oriented to the visible face, against
/// the direction to the eye.
fn cosine(point: trace::CardPoint, eye: [f32; 3]) -> (bool, f32) {
    let x = SLOPE[0] * (1.0 - 2.0 * point.s);
    let normal = [x, 0.0, SLOPE[2]];
    let world = card_world(point);
    let to_eye: [f32; 3] = std::array::from_fn(|i| eye[i] - world[i]);
    let front = to_eye[2] > 0.0;
    let length = |v: [f32; 3]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let dot: f32 =
        (0..3).map(|i| normal[i] * to_eye[i]).sum::<f32>() / (length(normal) * length(to_eye));
    (front, if front { dot } else { -dot })
}

/// Write `<name>.gltf` and `<name>.bin`: two triangles over x in [−0.5, 0.5], y in [0.2, 1.2].
fn write_card(directory: &Path, name: &str, normals: [[f32; 3]; 2], reversed: bool) {
    let [left, right] = normals;
    let positions: [[f32; 3]; 4] = [
        [-0.5, 0.2, 0.0],
        [0.5, 0.2, 0.0],
        [0.5, 1.2, 0.0],
        [-0.5, 1.2, 0.0],
    ];
    let normals = [left, right, right, left];
    let uvs: [[f32; 2]; 4] = [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]];
    let indices: [u32; 6] = if reversed {
        [0, 2, 1, 0, 3, 2]
    } else {
        [0, 1, 2, 0, 2, 3]
    };
    let mut bin = Vec::new();
    bin.extend_from_slice(bytemuck::cast_slice(&positions));
    bin.extend_from_slice(bytemuck::cast_slice(&normals));
    bin.extend_from_slice(bytemuck::cast_slice(&uvs));
    bin.extend_from_slice(bytemuck::cast_slice(&indices));
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"mesh":0}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":3}}]}}],
"buffers":[{{"uri":"{name}.bin","byteLength":{}}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":48}},{{"buffer":0,"byteOffset":48,"byteLength":48}},
{{"buffer":0,"byteOffset":96,"byteLength":32}},{{"buffer":0,"byteOffset":128,"byteLength":24}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-0.5,0.2,0.0],"max":[0.5,1.2,0.0]}},
{{"bufferView":1,"componentType":5126,"count":4,"type":"VEC3"}},
{{"bufferView":2,"componentType":5126,"count":4,"type":"VEC2"}},
{{"bufferView":3,"componentType":5125,"count":6,"type":"SCALAR"}}]}}"#,
        bin.len()
    );
    fs::write(directory.join(format!("{name}.bin")), bin).expect("card buffer");
    fs::write(directory.join(format!("{name}.gltf")), json).expect("card");
}

fn cook(scratch: &Scratch) -> PathBuf {
    let source = scratch.join("source");
    fs::create_dir_all(source.join("meshes")).expect("mesh directory");
    fs::create_dir_all(source.join("textures")).expect("texture directory");
    let mirror = |n: [f32; 3]| [-n[0], n[1], n[2]];
    let negate = |n: [f32; 3]| n.map(|x| -x);
    let meshes = source.join("meshes");
    write_card(&meshes, "card", [SLOPE, mirror(SLOPE)], false);
    write_card(
        &meshes,
        "card_rear",
        [negate(SLOPE), negate(mirror(SLOPE))],
        true,
    );
    write_card(&meshes, "card_flat", [[0.0, 0.0, 1.0]; 2], false);
    demo::write_checker_png(&source.join("textures/white.png"), 8, [235, 235, 235]).expect("white");
    demo::write_checker_png(
        &source.join("textures/still.linear.png"),
        8,
        [235, 235, 235],
    )
    .expect("wind mask");
    let store = AssetStore::new(scratch.join("store"));
    let mut cooker = Cooker::open(CookConfig {
        source,
        store: store.root().to_path_buf(),
        profiles: vec![Profile::Portable],
        quality: Quality::Fast,
        durability: Durability::Process,
    })
    .expect("cooker");
    assert_eq!(cooker.cook_all().expect("cook").failed, []);
    store.root().to_path_buf()
}

fn placement(arm: Arm) -> MeshPlacement {
    let mesh = match arm {
        Arm::Flat => "meshes/card_flat",
        Arm::RigidRear => "meshes/card_rear",
        _ => "meshes/card",
    };
    let placement = MeshPlacement::new(mesh, "textures/white").material(CookedMaterial {
        base_colour: [0.8, 0.8, 0.8, 1.0],
        roughness: 0.8,
        metalness: 0.0,
    });
    match arm {
        Arm::RigidFront | Arm::RigidRear => placement,
        Arm::Opaque | Arm::Cutout | Arm::Flat => placement.foliage(FoliageBatch {
            wind_mask: "textures/still".into(),
            wind: [0.0, 0.0],
            cutout: arm == Arm::Cutout,
            instances: vec![FoliageInstance {
                id: 0x09_0001,
                root: [0.0; 3],
                scale: 1.0,
                yaw_degrees: 0.0,
            }],
        }),
    }
}

/// Every arm's image at every orbit pose, drawn by one host per arm that turns its camera.
fn render(
    caps: &DeviceCapabilities,
    queue: &wgpu::Queue,
    store: &Path,
    poses: &[f32],
) -> Vec<Vec<Vec<u8>>> {
    ARMS.iter()
        .map(|&arm| {
            let camera = Arc::new(Mutex::new(view(poses[0])));
            let mut scene = SyntheticScene::grid(1).expect("scene");
            scene.view = view(poses[0]);
            scene.sun_shadows = false;
            scene.instances[0].deactivate();
            let mut host = pollster::block_on(FrameHost::new(
                caps,
                queue,
                FrameConfig {
                    render_extent: [SIDE; 2],
                    surface: None,
                },
                World,
                Orbit(Arc::clone(&camera)),
                scene,
                EXPOSURE,
            ))
            .expect("host");
            let mut config = CookedConfig::new(store.to_path_buf(), vec![placement(arm)]);
            config.draw_path = CookedDrawPath::Direct;
            let cooked = CookedAssets::new(config).expect("cooked");
            let stats = cooked.stats();
            host.set_scene_contribution(Box::new(cooked))
                .expect("contribution");
            await_drawn(&mut host, &stats, Drawn::Any).expect("drawn");
            for _ in 0..4 {
                host.capture_pixels().expect("settle");
            }
            poses
                .iter()
                .map(|&azimuth| {
                    *camera.lock().expect("view") = view(azimuth);
                    host.capture_pixels().expect("pose")
                })
                .collect()
        })
        .collect()
}

/// The judged traces of one foliage mode, by face.
struct Faces {
    front: Vec<Sample>,
    rear: Vec<Sample>,
    /// Tracked points interior in the smooth mode and the flat-normal control alike.
    coverage: [usize; 2],
}

fn traces(images: &[Vec<Vec<u8>>], mode: Arm, poses: &[f32]) -> Faces {
    let column = |arm: Arm| ARMS.iter().position(|a| *a == arm).expect("arm");
    let points = trace::card_points();
    let mut faces = Faces {
        front: Vec::new(),
        rear: Vec::new(),
        coverage: [0; 2],
    };
    for (pose, &azimuth) in poses.iter().enumerate() {
        let view = view(azimuth);
        let projection = view.view_proj_columns();
        let eye = eye(azimuth);
        for (index, &point) in points.iter().enumerate() {
            let (front, cosine) = cosine(point, eye);
            let control = if front {
                Arm::RigidFront
            } else {
                Arm::RigidRear
            };
            let Some(at) = trace::project(&projection, card_world(point), SIDE) else {
                continue;
            };
            let image = |arm| Image {
                side: SIDE,
                rgba: &images[column(arm)][pose],
            };
            let (Some(actual), Some(control)) = (
                trace::interior(&[image(mode), image(control)], at),
                trace::interior(&[image(control), image(mode)], at),
            ) else {
                continue;
            };
            if trace::interior(&[image(Arm::Flat)], at).is_some() {
                faces.coverage[usize::from(!front)] += 1;
            }
            let sample = Sample {
                pose,
                point: index,
                cosine,
                actual,
                control,
            };
            if front {
                faces.front.push(sample);
            } else {
                faces.rear.push(sample);
            }
        }
    }
    faces
}

fn dump(directory: &Path, name: &str, rgba: &[u8]) {
    let mut ppm = format!("P6\n{SIDE} {SIDE}\n255\n").into_bytes();
    for px in rgba.as_chunks::<4>().0 {
        ppm.extend_from_slice(&px[..3]);
    }
    fs::write(directory.join(format!("{name}.ppm")), ppm).expect("dump");
}

/// The orbit proof, run inside an existing cooked-view Metal case on its device.
#[expect(clippy::print_stderr, reason = "report the judged traces in evidence")]
pub(super) fn both_faces_stay_lit_through_edge_on(caps: &DeviceCapabilities, queue: &wgpu::Queue) {
    let began = Instant::now();
    let scratch = Scratch::new("two-sided-card");
    let store = cook(&scratch);
    let poses = orbit();
    let images = render(caps, queue, &store, &poses);
    let drawn = began.elapsed();
    let mut report = String::new();
    let mut failures = Vec::new();
    for mode in [Arm::Opaque, Arm::Cutout] {
        let faces = traces(&images, mode, &poses);
        for (face, samples) in [("front", &faces.front), ("rear", &faces.rear)] {
            let verdict = trace::judge(samples, 400, trace::TOLERANCE);
            let coverage = faces.coverage[usize::from(face == "rear")];
            writeln!(
                report,
                "{mode:?} {face}: {verdict:?}; flat-normal coverage {coverage} of {} samples",
                samples.len()
            )
            .expect("report");
            if verdict.is_err() || coverage != samples.len() {
                failures.push(format!("{mode:?} {face}: {verdict:?}, coverage {coverage}"));
            }
        }
    }
    writeln!(
        report,
        "{} poses, {} arms, {SIDE} px; drawn in {:.2} s, judged in {:.2} s",
        poses.len(),
        ARMS.len(),
        drawn.as_secs_f64(),
        began.elapsed().as_secs_f64()
    )
    .expect("report");
    eprint!("two-sided orbit:\n{report}");
    if let Some(directory) = std::env::var_os("THRUM_TWO_SIDED_REPORT") {
        let directory = Path::new(&directory);
        fs::create_dir_all(directory).expect("report directory");
        fs::write(directory.join("orbit.txt"), &report).expect("report");
        for (arm, images) in ARMS.iter().zip(&images) {
            for (pose, rgba) in images.iter().enumerate() {
                let azimuth = poses[pose];
                if [-150.0, -70.0, -50.0, 0.0, 50.0, 70.0, 130.0, 180.0].contains(&azimuth) {
                    dump(directory, &format!("{arm:?}-{azimuth:+04}"), rgba);
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "two-sided foliage lost its smooth lighting: {failures:?}"
    );
}
