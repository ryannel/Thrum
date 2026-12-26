//! A model named and nothing else draws the materials its own glTF gives it: the relief of its
//! normal map faces the way its image is turned, whether the mesh is rigid or a skin, its lit
//! sign shines the same at any exposure, and its cut-out card has holes that Sunlight passes.

use std::{
    fs,
    path::Path,
    sync::{Arc, Mutex},
};

use thrum_asset::{AssetStore, Profile};
use thrum_asset_gpu::{
    CookedAssets, CookedConfig, Drawn, MeshPlacement, SkinnedPlacement, await_drawn,
};
use thrum_cook::demo::{ModelWriter, Part, normal_texel};
use thrum_cook::{CookConfig, Cooker, Durability, Quality};
use thrum_render::{
    capabilities::DeviceCapabilities,
    contribution::{SecondaryViewRequest, ViewAir},
    extract::{ExtractReport, RenderExtractor, SourceTick},
    pick::Thing,
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource},
    synthetic::{
        FrameLighting, PhotometricEnvironment, SyntheticPointLight, SyntheticScene, SyntheticView,
    },
};
use thrum_test_support::{Opened, Scratch, target::SIZE};

use super::support::{Fixture, Scene, Witness, World, camera};

pub(super) const EXPOSURE: f32 = 0.0001;
pub(super) const SUN_LUX: f32 = 12_000.0;
/// The Sun stands to the right, above and in front of every panel.
const SUN: [f64; 3] = [0.5, 0.5, 0.7];

#[derive(Clone, Copy)]
struct Shot(SyntheticView, FrameLighting, SyntheticPointLight);

struct Lit(Arc<Mutex<Shot>>);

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
        let Shot(view, lighting, _) = *self.0.lock().expect("shot");
        Ok(SceneFrame { view, lighting })
    }
    fn sample_local_lights(&self, _: SourceTick, _: f32, lights: &mut [SyntheticPointLight]) {
        lights.fill(self.0.lock().expect("shot").2);
    }
}

fn light(sun_lux: f64) -> FrameLighting {
    FrameLighting::Photometric(PhotometricEnvironment {
        toward_sun: SUN.map(|axis| axis / SUN.iter().map(|x| x * x).sum::<f64>().sqrt()),
        sun_lux,
        sun_colour: [1.0; 3],
        ambient_lux: [sun_lux * 0.02; 3],
        background_radiance: [0.0; 3],
    })
}

/// A ridge down the middle of the image: its left half leans left and its right half right.
/// `turned` turns the image a quarter turn, relief and all, so the ridge runs across and its
/// upper half leans up.
fn ridge(turned: bool) -> ModelWriter {
    let mut model = ModelWriter::default();
    let relief = model
        .texture(8, 8, |x, y| {
            if turned {
                normal_texel(0.0, if y < 4 { 0.8 } else { -0.8 })
            } else {
                normal_texel(if x < 4 { -0.8 } else { 0.8 }, 0.0)
            }
        })
        .expect("relief");
    let plain = model
        .material(&format!(
            r#"{{"normalTexture":{{"index":{relief}}},"pbrMetallicRoughness":{{"metallicFactor":0}}}}"#
        ))
        .expect("material");
    let panel = || Part::panel([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let beside = |x: f32| Part::panel([x, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    model.part(panel(), Some(plain));
    model.part(beside(SPACING).mirrored_texture(), Some(plain));
    model
}

/// Far enough apart that a camera looking at one panel sees none of the others.
const SPACING: f32 = 16.0;
const STAND: f32 = 10.0 * SPACING;
const FLAGS: f32 = 13.0 * SPACING;

/// A green card whose right half is cut away, in front of a wall, and a sign that shines orange.
fn stand() -> ModelWriter {
    let mut model = ModelWriter::default();
    let half = model
        .texture(8, 8, |x, _| [40, 180, 40, if x < 4 { 255 } else { 0 }])
        .expect("card");
    let glow = model
        .texture(8, 8, |_, _| [255, 128, 0, 255])
        .expect("sign");
    let mut material = |json: String| model.material(&json).expect("material");
    let card = material(format!(
        r#"{{"alphaMode":"MASK","doubleSided":true,"pbrMetallicRoughness":{{"metallicFactor":0,"baseColorTexture":{{"index":{half}}}}}}}"#
    ));
    let sign = material(format!(
        r#"{{"pbrMetallicRoughness":{{"baseColorFactor":[0,0,0,1]}},"emissiveFactor":[1,1,1],"emissiveTexture":{{"index":{glow}}}}}"#
    ));
    let (right, up) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    model.part(
        Part::panel([0.0, 0.0, -1.0], [4.0, 0.0, 0.0], [0.0, 4.0, 0.0]),
        None,
    );
    model.part(Part::panel([0.0; 3], right, up), Some(card));
    model.part(Part::panel([SPACING, 0.0, 0.0], right, up), Some(sign));
    model
}

/// A flag, red on the left and blue on the right, green above and black below, whose own
/// material shows its image once in the middle third: clamped across U and mirrored across V,
/// through the second set of texture coordinates. The first set lays the image on whole.
fn flag() -> ModelWriter {
    let mut model = ModelWriter::default();
    let halves = model
        .texture(8, 8, |x, y| {
            let green = if y < 4 { 160 } else { 0 };
            if x < 4 {
                [230, green, 0, 255]
            } else {
                [0, green, 230, 255]
            }
        })
        .expect("flag");
    model
        .sampler(halves, r#"{"wrapS":33071,"wrapT":33648,"magFilter":9728}"#)
        .expect("sampler");
    let cloth = model
        .material(&format!(
            r#"{{"pbrMetallicRoughness":{{"metallicFactor":0,"baseColorTexture":{{"index":{halves},"texCoord":1}}}}}}"#
        ))
        .expect("material");
    let third = |axis: f32| axis * 3.0 - 1.0;
    model.part(
        Part::panel([0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0])
            .second_texture(|[u, v]| [third(u), third(v)]),
        Some(cloth),
    );
    model
}

fn cook(scratch: &Scratch) -> std::path::PathBuf {
    let source = scratch.join("source");
    fs::create_dir_all(&source).expect("source folder");
    for (name, turned) in [("ridge", false), ("turned", true)] {
        let model = ridge(turned);
        model
            .write_glb(&source.join(format!("{name}.glb")))
            .expect("rigid");
        model
            .write_skinned(&source, &format!("{name}-skin"))
            .expect("skin");
    }
    stand().write_glb(&source.join("stand.glb")).expect("stand");
    flag().write_glb(&source.join("flag.glb")).expect("flag");
    flag()
        .write_skinned(&source, "flag-skin")
        .expect("flag as a skin");
    // A head cooks no clip of its own, so this one-joint rig stands still for its skeleton.
    fs::write(
        source.join("still.thanim"),
        r#"{"convention":"in_place","duration":1.0,
            "joints":[{"name":"root","parent":null,"rest":[[0,0,0],[0,0,0,1],[1,1,1]]}],
            "vertices":[{"position":[0,0,0],"normal":[0,0,1],"uv":[0,0],"joints":[0,0,0,0],"weights":[1,0,0,0]},
                {"position":[1,0,0],"normal":[0,0,1],"uv":[0,0],"joints":[0,0,0,0],"weights":[1,0,0,0]},
                {"position":[0,1,0],"normal":[0,0,1],"uv":[0,0],"joints":[0,0,0,0],"weights":[1,0,0,0]}],
            "triangles":[[0,1,2]],
            "poses":[[[[0,0,0],[0,0,0,1],[1,1,1]]],[[[0,0,0],[0,0,0,1],[1,1,1]]]]}"#,
    )
    .expect("clip");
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

pub(super) struct Models {
    host: FrameHost<World, Lit>,
    shot: Arc<Mutex<Shot>>,
    pub(super) stats: Arc<Mutex<thrum_asset_gpu::CookedStats>>,
}

impl Models {
    fn new(
        queue: &wgpu::Queue,
        caps: &DeviceCapabilities,
        store: &Path,
        light: [f32; 2],
        meshes: Vec<MeshPlacement>,
        skinned: Vec<SkinnedPlacement>,
    ) -> Self {
        let mut config = CookedConfig::new(store.to_path_buf(), meshes);
        config.skinned = skinned;
        Self::open(queue, caps, light, config)
    }

    /// A lit scene with only what `config` draws.
    pub(super) fn open(
        queue: &wgpu::Queue,
        caps: &DeviceCapabilities,
        light: [f32; 2],
        config: CookedConfig,
    ) -> Self {
        Self::open_by_a_lamp(queue, caps, light, config, None)
    }

    /// The same beside a lamp whose light casts shadows, which each picture may move.
    pub(super) fn open_by_a_lamp(
        queue: &wgpu::Queue,
        caps: &DeviceCapabilities,
        [exposure, sun_lux]: [f32; 2],
        config: CookedConfig,
        lamp: Option<SyntheticPointLight>,
    ) -> Self {
        let view = camera([0.0, 0.0, 4.0], [0.0; 3])
            .with_sun_shadow_profile(1, 32.0)
            .expect("shadows");
        let shot = Arc::new(Mutex::new(Shot(
            view,
            light(sun_lux.into()),
            lamp.unwrap_or(SyntheticPointLight::DARK),
        )));
        let mut scene = SyntheticScene::grid(1).expect("scene");
        scene.view = view;
        scene.sun_shadows = true;
        scene.instances[0].deactivate();
        scene.lamp_shadows = lamp.is_some();
        scene.local_lights.extend(lamp);
        let mut host = pollster::block_on(FrameHost::new(
            caps,
            queue,
            FrameConfig {
                render_extent: [SIZE; 2],
                surface: None,
            },
            World,
            Lit(Arc::clone(&shot)),
            scene,
            exposure,
        ))
        .expect("host");
        let assets = CookedAssets::new(config).expect("cooked");
        let stats = assets.stats();
        host.set_scene_contribution(Box::new(assets))
            .expect("attach models");
        await_drawn(&mut host, &stats, Drawn::Any).expect("resident models");
        Self { host, shot, stats }
    }

    /// The picture from `distance` in front of the point `at`, behind it when negative.
    pub(super) fn picture(&mut self, at: [f32; 3], distance: f32) -> Picture {
        self.pictures(at, distance, 3)
    }

    /// The first picture from there, before anything could settle.
    pub(super) fn first_picture(&mut self, at: [f32; 3], distance: f32) -> Picture {
        self.pictures(at, distance, 1)
    }

    fn pictures(&mut self, at: [f32; 3], distance: f32, count: usize) -> Picture {
        let view = camera([at[0], at[1], at[2] + distance], at)
            .with_sun_shadow_profile(1, 32.0)
            .expect("shadows");
        self.shot.lock().expect("shot").0 = view;
        let mut pixels = Vec::new();
        for _ in 0..count {
            pixels = self.host.capture_pixels().expect("pixels");
        }
        Picture { view, pixels }
    }

    /// Light the next pictures with another lamp.
    pub(super) fn light_with(&self, lamp: SyntheticPointLight) {
        self.shot.lock().expect("shot").2 = lamp;
    }

    /// The box that a copy fills on the last picture.
    pub(super) fn copy_box(&self, key: u64) -> Option<[f32; 4]> {
        let copy = Thing::Piece {
            system: thrum_asset_gpu::COPIES,
            key,
            part: 0,
        };
        self.host.thing_box(&copy, [SIZE, SIZE])
    }
}

pub(super) struct Picture {
    view: SyntheticView,
    pixels: Vec<u8>,
}

impl Picture {
    /// The colour drawn where the camera sees `point`.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a point in view lies within the picture"
    )]
    pub(super) fn at(&self, point: [f32; 3]) -> [f32; 3] {
        let [x, y] = self.pixel(point).map(|side| side as usize);
        let offset = (y * SIZE as usize + x) * 4;
        std::array::from_fn(|channel| f32::from(self.pixels[offset + channel]))
    }

    /// Where the camera sees `point`, in pixels.
    pub(super) fn pixel(&self, point: [f32; 3]) -> [f32; 2] {
        let clip = glam::Mat4::from_cols_array_2d(&self.view.view_proj_columns())
            .project_point3(point.into());
        [clip.x, -clip.y].map(|clip| (clip * 0.5 + 0.5) * SIZE as f32)
    }

    fn brightness(&self, point: [f32; 3]) -> f32 {
        self.at(point).iter().sum::<f32>() / 3.0
    }

    /// Brightness right, left, above and below the middle of the panel at `x`.
    fn sides(&self, x: f32) -> [f32; 4] {
        [[0.5, 0.0], [-0.5, 0.0], [0.0, 0.5], [0.0, -0.5]]
            .map(|[dx, dy]| self.brightness([x + dx, dy + 0.05, 0.0]))
    }
}

#[test]
fn a_model_draws_the_materials_in_its_own_file() {
    let Some(Opened {
        device,
        queue,
        capabilities,
        ..
    }) = thrum_test_support::open(
        "cooked model materials",
        Some(wgpu::Backend::Metal),
        thrum_test_support::Profile::Portable,
        &thrum_test_support::Restriction::default(),
    )
    else {
        return;
    };
    let (queue, caps) = (&queue, &capabilities);
    let scratch = Scratch::new("model-materials");
    let store = cook(&scratch);
    let model = |name: &str, x: f32| MeshPlacement::model(name).at([x, 0.0, 0.0]);
    let skin = |name: &str, x: f32| {
        SkinnedPlacement::new(
            model(&format!("{name}/skin"), x),
            format!("{name}/skeleton"),
            "still/clip",
        )
    };
    // The three scenes share no state, and most of their time is Metal compiling pipelines.
    std::thread::scope(|scope| {
        scope.spawn(|| {
            // Eight times the exposure in an eighth of the light: the same picture, sign included.
            let mut dusk = Models::new(
                queue,
                caps,
                &store,
                [EXPOSURE * 8.0, SUN_LUX / 8.0],
                vec![model("stand", 0.0)],
                Vec::new(),
            );
            check_stand(&mut dusk, 0.0);
        });
        scope.spawn(|| {
            a_second_view_draws_the_same_model(&Fixture {
                caps,
                device: &device,
                queue,
            });
        });
        let mut models = Models::new(
            queue,
            caps,
            &store,
            [EXPOSURE, SUN_LUX],
            vec![
                model("ridge", 0.0),
                model("turned", 2.0 * SPACING),
                // The panel itself turned a quarter turn carries its relief round with it.
                MeshPlacement::model("ridge")
                    .rotate_degrees([0.0, 0.0, 1.0], 90.0)
                    .at([4.0 * SPACING, 0.0, 0.0]),
                model("stand", STAND),
                model("flag", FLAGS),
                // The same mesh dressed by name lays the image on by the first set, repeating.
                MeshPlacement::new("flag", "flag#0.colour").at([FLAGS + SPACING, 0.0, 0.0]),
            ],
            vec![
                skin("ridge-skin", 5.0 * SPACING),
                skin("turned-skin", 7.0 * SPACING),
                skin("flag-skin", FLAGS + 2.0 * SPACING),
            ],
        );
        check_ridges(&mut models);
        check_stand(&mut models, STAND);
        check_flags(&mut models);
    });
}

/// The half of every ridge that leans to the Sun is the bright one.
fn check_ridges(models: &mut Models) {
    // The second panel of each model wears its image back to front, where the frame is
    // left-handed: the half that leans right is then on the left, leaning left.
    for (name, slot, across) in [
        ("ridge", 0.0, true),
        ("mirrored ridge", 1.0, true),
        ("turned image", 2.0, false),
        ("mirrored turned image", 3.0, false),
        ("turned panel", 4.0, false),
        ("skinned ridge", 5.0, true),
        ("mirrored skinned ridge", 6.0, true),
        ("skinned turned image", 7.0, false),
        ("mirrored skinned turned image", 8.0, false),
    ] {
        let x = slot * SPACING;
        let [right, left, above, below] = models.picture([x, 0.0, 0.0], 3.0).sides(x);
        let (lit, unlit, even) = if across {
            (right, left, above - below)
        } else {
            (above, below, right - left)
        };
        assert!(
            lit > unlit * 1.5 && lit > 60.0,
            "{name}: the half that leans to the Sun is brighter: {right} {left} {above} {below}"
        );
        if across {
            assert!(even.abs() < 4.0, "{name}: the ridge is even along itself");
        }
    }
}

/// A mirror or monitor draws a model as the main camera would from the same place, shadows
/// included.
fn a_second_view_draws_the_same_model(fixture: &Fixture<'_>) {
    let eye = camera([0.4, 1.7, 5.0], [0.0, 0.75, 0.0]);
    let away = camera([0.4, 3.7, 5.0], [2.0, 3.7, 8.0]);
    let draw = |view: &SyntheticView, side, witness| {
        let rock = MeshPlacement::model("meshes/rock").scale(1.3).on_ground();
        let scene = Scene {
            placements: vec![rock],
            configure: &|_| {},
            light: super::support::LIGHT,
            settle: 0,
        };
        fixture.draw_with(view, side, witness, scene)
    };
    let shadowed = eye.with_sun_shadow_profile(1, 128.0).expect("shadows");
    let expected = draw(&shadowed, 32, Witness::Main);
    let request = SecondaryViewRequest::new(&eye, [32, 32], None, ViewAir::Camera)
        .expect("request")
        .with_shadows(1, 128.0)
        .expect("shadows");
    let actual = draw(&away, 64, Witness::View(Box::new(request)));
    super::compare(&expected.pixels, &actual.pixels);
}

/// A model reads its image by its own coordinates and sampler, and a texture named for the same
/// mesh by the first coordinates.
fn check_flags(models: &mut Models) {
    let mut flag = |slot: f32| {
        let x = FLAGS + slot * SPACING;
        let picture = models.picture([x, 0.0, 0.0], 3.0);
        move |dx: f32, y: f32| {
            let [red, green, blue] = picture.at([x + dx, y, 0.0]);
            (red > blue, green > red.max(blue) * 0.4)
        }
    };
    for (name, slot) in [("model", 0.0), ("skin", 2.0)] {
        let shown = flag(slot);
        // Across, the edge colours stretch from the middle third to both sides.
        for dx in [-0.9, -0.5, -0.1, 0.1, 0.5, 0.9] {
            assert_eq!(shown(dx, 0.1).0, dx < 0.0, "{name}: across at {dx}");
        }
        // Up, the image turns over at each edge of the middle third.
        let up = [-0.9, -0.5, -0.1, 0.1, 0.5, 0.9];
        for (y, green) in up.into_iter().zip([true, false, false, true, true, false]) {
            assert_eq!(shown(-0.1, y).1, green, "{name}: up at {y}");
        }
    }
    let shown = flag(1.0);
    for (dx, y) in [(-0.9, 0.9), (-0.1, 0.1), (0.1, -0.1), (0.9, -0.9)] {
        assert_eq!(shown(dx, y), (dx < 0.0, y > 0.0), "named at {dx} {y}");
    }
}

/// The stand placed at `x`: its sign shines, and its card is green where it is not cut away.
fn check_stand(models: &mut Models, x: f32) {
    let sign = models.picture([x + SPACING, 0.0, 0.0], 3.0);
    let [red, green, blue] = sign.at([x + SPACING, 0.0, 0.0]);
    assert!(
        red > 180.0 && green > 80.0 && green < red - 40.0 && blue < 60.0,
        "the sign shines orange: {red} {green} {blue}"
    );
    let card = models.picture([x, 0.0, 0.0], 4.0);
    let leaf = card.at([x - 0.5, 0.0, 0.0]);
    assert!(
        leaf[1] > leaf[0] * 1.5,
        "the card's left half is green: {leaf:?}"
    );
    let hole = card.at([x + 0.5, 0.6, 0.0]);
    assert!(
        (hole[0] - hole[1]).abs() < 8.0 && hole[0] > 60.0,
        "the wall shows through the hole: {hole:?}"
    );
    // One metre behind, the Sun has moved every shadow 5/7 left and 5/7 down.
    let behind = |dx: f32, y: f32| [x + dx - 5.0 / 7.0, y - 5.0 / 7.0, -1.0];
    let shaded = card.brightness(behind(-0.7, -0.6));
    let through = card.brightness(behind(0.5, -0.8));
    assert!(
        through > shaded * 2.0,
        "Sunlight passes the hole and not the leaf: {through} {shaded}"
    );
    let back = models.picture([x, 0.0, -0.2], -0.7).at([x - 0.3, 0.0, 0.0]);
    assert!(back[1] > back[0] * 1.2, "the card has a back: {back:?}");
}
