//! The material hook's submitted pixels on one resident rock, for both indexed draw paths.

use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use thrum_asset_gpu::{
    CookedAssets, CookedConfig, CookedDrawPath, CookedStats, Drawn, MaterialHook, MaterialOutcome,
    MaterialReload, MeshPlacement, await_drawn, draw_endpoint,
};
use thrum_render::{
    capabilities::DeviceCapabilities,
    runtime::{FrameConfig, FrameHost},
    synthetic::SyntheticScene,
};
use thrum_test_support::{Opened, Profile, Restriction, target::SIZE, wait};

use super::support::{Source, World, camera};

type Host = FrameHost<World, Source>;

const LIMIT: Duration = Duration::from_secs(8);
// Keep the fixture's daylight below clipping so the rock's materials differ in the SDR readback.
const EXPOSURE: f32 = 0.0001;

const BLUE: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    out.base_colour = vec4(0.0, 0.0, 1.0, 1.0);
    out.roughness = 1.0;
    return out;
}";

const GREEN: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    out.base_colour = vec4(0.2, 1.0, 0.3, 1.0);
    out.roughness = 0.3;
    return out;
}";

/// Produce NaN and infinity from a runtime value, in every factor the hook can write.
const NON_FINITE: &str =
    "fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
    var out = surface;
    let zero = at.uv.x * 0.0;
    out.base_colour = vec4(zero / zero);
    out.roughness = 1.0 / zero;
    out.metalness = zero / zero;
    out.emissive = vec3(1.0 / zero);
    out.occlusion = zero / zero;
    return out;
}";

fn hook(name: &str, source: &str) -> MaterialHook {
    MaterialHook {
        name: name.into(),
        source: source.into(),
    }
}

fn open() -> Option<Opened> {
    thrum_test_support::open(
        "cooked material reload",
        cfg!(target_os = "macos").then_some(wgpu::Backend::Metal),
        Profile::Portable,
        &Restriction::default(),
    )
}

fn select_path(caps: DeviceCapabilities, path: CookedDrawPath) -> DeviceCapabilities {
    if path == CookedDrawPath::Direct {
        caps.without_indirect_execution()
    } else {
        caps
    }
}

struct Fixture {
    host: Host,
    assets: CookedAssets,
}

impl Fixture {
    fn new(queue: &wgpu::Queue, caps: &DeviceCapabilities) -> Self {
        let view = camera([0.4, 1.7, 4.0], [0.0, 0.75, 0.0]);
        let mut scene = SyntheticScene::grid(1).expect("scene");
        scene.view = view;
        scene.instances[0].deactivate();
        let host = pollster::block_on(FrameHost::new(
            caps,
            queue,
            FrameConfig {
                render_extent: [SIZE; 2],
                surface: None,
            },
            World,
            Source(view, super::support::LIGHT),
            scene,
            EXPOSURE,
        ))
        .expect("host");
        let store = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
        let rock = MeshPlacement::new("meshes/rock", "textures/white")
            .scale(1.3)
            .on_ground();
        let assets = CookedAssets::new(CookedConfig::new(store, vec![rock])).expect("cooked");
        Self { host, assets }
    }

    fn attach(self, path: CookedDrawPath) -> (Host, Arc<Mutex<CookedStats>>) {
        let Self { mut host, assets } = self;
        let stats = assets.stats();
        host.set_scene_contribution(Box::new(assets))
            .expect("attach rock");
        assert_eq!(stats.lock().expect("stats").draw_path, Some(path));
        (host, stats)
    }
}

fn until_outcome<T>(
    material: &MaterialReload,
    serial: u64,
    mut submit: impl FnMut() -> T,
) -> (T, MaterialOutcome) {
    wait::until("submitted material outcome", LIMIT, || {
        let result = submit();
        material
            .take_outcomes()
            .into_iter()
            .find(|outcome| outcome.serial() == Some(serial))
            .map(|outcome| (result, outcome))
    })
}

fn capture(host: &mut Host) -> Vec<u8> {
    let pixels = host.capture_pixels().expect("submitted pixels");
    assert_eq!(pixels.len(), (SIZE * SIZE * 4) as usize);
    pixels
}

fn promoted_pixels(host: &mut Host, material: &MaterialReload, serial: u64) -> Vec<u8> {
    let ((), outcome) = until_outcome(material, serial, || {
        draw_endpoint(host).expect("submit material reload");
    });
    assert!(
        matches!(outcome, MaterialOutcome::Promoted { .. }),
        "{outcome}"
    );
    capture(host)
}

fn changed_pixels(a: &[u8], b: &[u8]) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(a, b)| a[..3].iter().zip(&b[..3]).any(|(x, y)| x.abs_diff(*y) > 12))
        .count()
}

fn is_blue([r, g, b, _]: [u8; 4]) -> bool {
    b > r.max(g).saturating_add(12)
}

#[track_caller]
fn assert_visible_change(a: &[u8], b: &[u8]) {
    let changed = changed_pixels(a, b);
    assert!(changed > a.len() / 4 / 100, "only {changed} pixels changed");
}

#[test]
fn requests_before_the_first_frame_draw_the_newest_hook_direct() {
    early_request(CookedDrawPath::Direct);
}

#[test]
fn requests_before_the_first_frame_draw_the_newest_hook_indirect() {
    early_request(CookedDrawPath::Indirect);
}

fn early_request(path: CookedDrawPath) {
    let Some(Opened {
        queue,
        capabilities,
        ..
    }) = open()
    else {
        return;
    };
    let fixture = Fixture::new(&queue, &select_path(capabilities, path));
    let material = fixture.assets.material();
    material.request(hook("early/green.wgsl", GREEN));
    let newest = material.request(hook("early/blue.wgsl", BLUE));
    let (mut host, stats) = fixture.attach(path);

    let early = promoted_pixels(&mut host, &material, newest);
    assert!(stats.lock().expect("stats").drawn.is_some());
    assert_eq!(material.accepted().as_deref(), Some("early/blue.wgsl"));

    // The neutral background and placement and the superseded green hook cannot produce
    // this blue signature. One readback proves material selection without extra reloads.
    let blue = early
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|&&pixel| is_blue(pixel))
        .count();
    assert!(blue > early.len() / 4 / 100, "only {blue} blue pixels");
}

#[test]
fn a_burst_during_a_compile_draws_the_newest_hook_direct() {
    burst(CookedDrawPath::Direct);
}

#[test]
fn a_burst_during_a_compile_draws_the_newest_hook_indirect() {
    burst(CookedDrawPath::Indirect);
}

fn burst(path: CookedDrawPath) {
    let Some(Opened {
        queue,
        capabilities,
        ..
    }) = open()
    else {
        return;
    };
    let fixture = Fixture::new(&queue, &select_path(capabilities, path));
    let material = fixture.assets.material();
    let (mut host, stats) = fixture.attach(path);
    await_drawn(&mut host, &stats, Drawn::Any).expect("resident rock");
    let placement = capture(&mut host);

    // All older hooks are green so blue pixels identify the newest hook.
    let older = [
        "burst/first.wgsl",
        "burst/second.wgsl",
        "burst/third.wgsl",
        "burst/fourth.wgsl",
    ]
    .map(|name| material.request(hook(name, GREEN)));
    let newest_name = "burst/blue.wgsl";
    let newest = material.request(hook(newest_name, BLUE));
    let mut outcomes = material.take_outcomes();

    // A worker can report supersession before or during these submissions. Read back each
    // submission so the pixels we keep are from the one that reports the newest outcome.
    let promoted_pixels = wait::until("newest burst outcome", LIMIT, || {
        let pixels = capture(&mut host);
        outcomes.extend(material.take_outcomes());
        outcomes
            .iter()
            .any(|outcome| outcome.serial() == Some(newest))
            .then_some(pixels)
    });
    assert_eq!(material.accepted().as_deref(), Some(newest_name));

    outcomes.sort_by_key(MaterialOutcome::serial);
    let (last, previous) = outcomes.split_last().expect("newest outcome");
    assert_eq!(
        previous,
        older.map(|serial| MaterialOutcome::Superseded { serial }),
    );
    assert!(
        matches!(last, MaterialOutcome::Promoted { serial, name, .. }
            if *serial == newest && name == newest_name),
        "{outcomes:?}"
    );
    let turned_blue = placement
        .as_chunks::<4>()
        .0
        .iter()
        .zip(promoted_pixels.as_chunks::<4>().0)
        .filter(|&(before, after)| !is_blue(*before) && is_blue(*after))
        .count();
    assert!(
        turned_blue > placement.len() / 4 / 100,
        "only {turned_blue} pixels turned blue on promotion"
    );
    draw_endpoint(&mut host).expect("submission after promotion");
    assert_eq!(material.take_outcomes(), []);
}

#[test]
fn a_hook_that_writes_non_finite_factors_draws_the_placement_material_on_each_path_with_translucent_closure_gpu()
 {
    // The sections share no state, and most of their time goes to Metal compiling variants none of
    // the others uses. Each opens its own device on its own thread; a failed one fails the test.
    std::thread::scope(|sections| {
        sections.spawn(super::translucent_closure::verify);
        sections.spawn(|| {
            non_finite(CookedDrawPath::Direct);
            non_finite(CookedDrawPath::Indirect);
            super::material_occlusion::an_ordinary_greyscale_occlusion_map_dims_ambient_light_alone(
            );
        });
        for section in [
            super::foliage_material::solid_and_cutout_plants_apply_hooks_in_main_and_mirror,
            super::foliage_material::a_hooked_windy_cutout_keeps_its_holes_and_restarts_motion,
        ] {
            sections.spawn(move || {
                if let Some(opened) = open() {
                    section(&opened.capabilities, &opened.device, &opened.queue);
                }
            });
        }
    });
}

fn non_finite(path: CookedDrawPath) {
    let Some(Opened {
        queue,
        capabilities,
        ..
    }) = open()
    else {
        return;
    };
    let fixture = Fixture::new(&queue, &select_path(capabilities, path));
    let material = fixture.assets.material();
    let (mut host, stats) = fixture.attach(path);
    await_drawn(&mut host, &stats, Drawn::Any).expect("resident rock");
    let placement = capture(&mut host);

    let serial = material.request(hook("non-finite.wgsl", NON_FINITE));
    let sanitized = promoted_pixels(&mut host, &material, serial);
    assert_eq!(
        placement, sanitized,
        "non-finite factors changed the placement"
    );
}

#[test]
fn a_replaced_device_draws_the_last_accepted_hook_and_retires_the_old_request_direct() {
    replace_device(CookedDrawPath::Direct);
}

#[test]
fn a_replaced_device_draws_the_last_accepted_hook_and_retires_the_old_request_indirect() {
    replace_device(CookedDrawPath::Indirect);
}

fn replace_device(path: CookedDrawPath) {
    let Some(Opened {
        gpu,
        device,
        queue,
        capabilities,
    }) = open()
    else {
        return;
    };
    let fixture = Fixture::new(&queue, &select_path(capabilities, path));
    let material = fixture.assets.material();
    let (mut host, stats) = fixture.attach(path);
    await_drawn(&mut host, &stats, Drawn::Any).expect("resident rock");
    let placement = capture(&mut host);

    let accepted = material.request(hook("hooks/blue.wgsl", BLUE));
    let before = promoted_pixels(&mut host, &material, accepted);
    assert_eq!(
        stats.lock().expect("stats").drawn_device_generation,
        Some(1)
    );
    assert_visible_change(&placement, &before);

    let (_device, queue, caps) = gpu
        .fresh_adapter()
        .device_with_hardware(Profile::Portable, &Restriction::default(), 2, &[])
        .expect("open replacement device");
    let caps = select_path(caps, path);
    let inputs = host.device_prepare_inputs().expect("replacement inputs");
    let mut candidate =
        pollster::block_on(inputs.prepare(&caps, &queue, None)).expect("prepared replacement");
    // Prepare the spare while the old hook is stable. The next request has no old-device
    // submission on which it could promote before publication.
    let outstanding = material.request(hook("hooks/green.wgsl", GREEN));
    device.destroy();
    host.publish_device(&mut candidate)
        .expect("published replacement");
    assert!(material.restoring());
    assert_eq!(stats.lock().expect("stats").draw_path, Some(path));
    let swaps = stats.lock().expect("stats").swaps.len();

    let ((), retired) = until_outcome(&material, outstanding, || {
        draw_endpoint(&mut host).expect("replacement submission");
    });
    assert_eq!(
        retired,
        MaterialOutcome::Retired {
            serial: outstanding
        }
    );

    wait::until("restaged rock and restored hook", LIMIT, || {
        draw_endpoint(&mut host).expect("replacement submission");
        let restaged = stats.lock().expect("stats").swaps.len() > swaps;
        (restaged && !material.restoring()).then_some(())
    });
    assert_eq!(material.accepted().as_deref(), Some("hooks/blue.wgsl"));
    let restored = capture(&mut host);
    assert_eq!(
        stats.lock().expect("stats").drawn_device_generation,
        Some(2)
    );
    assert_eq!(
        changed_pixels(&before, &restored),
        0,
        "restored hook changed"
    );

    let next = material.request(hook("hooks/green.wgsl", GREEN));
    let reloaded = promoted_pixels(&mut host, &material, next);
    assert_visible_change(&restored, &reloaded);
}
