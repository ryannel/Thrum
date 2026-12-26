//! Somebody with a torch in a closed room, on a device that traces rays and on one that does not.
use thrum_render::capabilities::HardwareRequest;

use super::*;

/// How a room is set up.
#[derive(Clone, Copy, Debug)]
struct Set {
    /// How far along z the person stands.
    at: f32,
    /// Whether they are one who carries things, or a thing with a lamp on it.
    walks: bool,
    /// Whether a shut door goes across the whole room, with its origin at their feet.
    shut: bool,
    /// Where the camera is, and what it looks at.
    seen: [[f32; 3]; 2],
}

thread_local! {
    static SET: Cell<Option<Set>> = const { Cell::new(None) };
}

fn scene(scene: &mut Scene) {
    let set = SET.get().expect("a set");
    let [eye, target] = set.seen;
    scene.sky(Sky::night());
    scene.camera(Camera3d::looking_at(eye, target).fov(70.0));
    scene.rules(crate::walkers3d::step);
    scene.on_enter(|mut level: LevelMut3d<'_>, mut entities: Entities<'_>| {
        let set = SET.get().expect("a set");
        enclose(&mut level);
        let body = Model::capsule(0.3, 1.8).standing().material(PLASTER);
        let at = Transform3d::from(vec3(0, 0, num(set.at)));
        let person = if set.walks {
            entities.spawn((at, body, Walker3d::new()))
        } else {
            entities.spawn((at, body))
        };
        let flame = Model::sphere(0.05).material(Material::glowing(Color::hex(0xff_9a3c)));
        let flame = entities.spawn((Transform3d::ORIGIN, flame, Light3d::glow(11).lumens(900)));
        let hand = Transform3d::at(0.45, 1.35, 0.2);
        entities.attach(flame).to(person).keep_local(hand);
        if set.shut {
            let door = Model::cuboid(6, 3, 0.06).standing().material(PLASTER);
            entities.spawn((Transform3d::ORIGIN, door));
        }
    });
}

/// The green of every pixel of the settled picture, from the darkest to the brightest.
fn picture(device: &OpenedDevice, set: Set) -> Outcome<Vec<u8>> {
    SET.set(Some(set));
    let game = Game::new("Carried").scene(scene).test()?;
    let mut host = Offscreen::new(
        Hosted::new(game, Assets::default(), None)?.offscreen(),
        &device.device,
        &device.capabilities,
        &device.queue,
        EXTENT,
    )?;
    host.enable_capture(1)?;
    let mut shown = Vec::new();
    for time in 1..24 {
        assert!(host.step_at(Duration::from_millis(100) * time)?.submitted);
        shown = readback(&mut host)?.rgba.as_chunks::<4>().0.to_vec();
    }
    keep(
        &format!("carried-{}-{}-{}", set.at, set.walks, set.shut),
        &shown,
    )?;
    let mut green: Vec<_> = shown.iter().map(|[_, green, ..]| *green).collect();
    green.sort_unstable();
    Ok(green)
}

pub(in super::super) fn rooms() -> Outcome {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::METAL;
    let instance = wgpu::Instance::new(descriptor);
    for hardware in ["ray-query", ""] {
        let hardware = HardwareRequest::parse(hardware)?;
        let recipe = DeviceRecipe {
            hardware: &hardware,
            ..DeviceRecipe::default()
        };
        let device: OpenedDevice = pollster::block_on(recipe.open(&instance, None))?;
        // From behind the door, over the floor to its foot.
        let behind = Set {
            at: 0.3,
            walks: true,
            shut: false,
            seen: [[0.0, 2.6, -2.8], [0.0, 0.0, -0.8]],
        };
        let open = picture(&device, behind)?;
        let shut = picture(
            &device,
            Set {
                shut: true,
                ..behind
            },
        )?;
        let middle = |picture: &[u8]| picture[picture.len() / 2];
        let (lit, dark) = (middle(&open), middle(&shut));
        println!("{hardware:?}: {lit} behind them, {dark} behind a shut door");
        assert!((30..80).contains(&lit) && dark < 3, "{lit}, {dark}");
        // From across the room, with the flame half a metre from the far wall.
        let far = Set {
            at: 2.3,
            seen: [[0.0, 1.6, -2.6], [0.0, 1.2, 3.0]],
            ..behind
        };
        let carried = picture(&device, far)?;
        let stood = picture(
            &device,
            Set {
                walks: false,
                ..far
            },
        )?;
        let white = |picture: &[u8]| picture.iter().filter(|green| **green > 235).count();
        let [(room, burnt), (_, bare)] =
            [&carried, &stood].map(|picture| (middle(picture), white(picture)));
        println!("{room} in the room, {burnt} white against {bare} of a lamp that nobody carries");
        assert!((30..80).contains(&room), "{room}");
        assert!(burnt * 5 < bare, "{burnt} of {bare}");
    }
    Ok(())
}
