// A lit 2D scene for the light proofs (RENDER-2D mechanism 10): an embedded test
// sheet, a background of a known colour, opaque sprites with a gap between them,
// unlit rows, and the picture's ambient colour and lights. The CPU reference is
// built from the scene's own colours and the mechanism's rules.

use super::sprite_fixture as fixture;
use thrum_render::{
    extract::{ExtractReport, RenderExtractor, SourceTick},
    runtime::{FrameConfig, FrameError, FrameHost, SceneFrame, SceneSource, SpriteSceneRequests},
    sprite::{
        EmbeddedSheet, SpriteFrame, SpriteLight, SpriteLighting, SpritePicture,
        SpritePictureLighting, SpriteRect, SpriteRow, SpriteScene, SpriteSink,
    },
    synthetic::{CaptureSource, FrameLighting},
};

pub(crate) const EXTENT: [u32; 2] = [128, 64];
pub(crate) const BACKGROUND: [u8; 4] = [180, 150, 120, 255];
pub(crate) const RED: [u8; 4] = [200, 60, 40, 255];
pub(crate) const BLUE: [u8; 4] = [50, 90, 210, 255];
pub(crate) const WHITE: [u8; 4] = [255; 4];
pub(crate) const AMBIENT: [f32; 3] = [0.25, 0.2, 0.35];

pub(crate) const CARD: u32 = 0;
pub(crate) const BACKGROUND_FRAME: u32 = 1;
pub(crate) const RED_FRAME: u32 = 2;
pub(crate) const BLUE_FRAME: u32 = 3;
pub(crate) const WHITE_FRAME: u32 = 4;

pub(crate) type LitHost = FrameHost<fixture::World, Lit>;

/// Texel `i` of the 16 by 16 card. Each channel takes every code once.
pub(crate) fn card_texel(i: u32) -> [u8; 3] {
    [i, (i * 7 + 3) % 256, (i * 13 + 5) % 256].map(|code| u8::try_from(code).expect("a code"))
}

/// A 16 by 17 sheet: the card, then one texel each of the background, red, blue and white.
pub(crate) fn sheet() -> EmbeddedSheet {
    let mut pixels = Vec::with_capacity(16 * 17 * 4);
    for i in 0..256 {
        pixels.extend(card_texel(i));
        pixels.push(255);
    }
    for x in 0..16 {
        pixels.extend(match x {
            0 => BACKGROUND,
            1 => RED,
            2 => BLUE,
            3 => WHITE,
            _ => [0; 4],
        });
    }
    let swatch = |x| SpriteRect {
        origin: [x, 16],
        size: [1, 1],
    };
    fixture::sheet(
        [16, 17],
        &pixels,
        &[
            SpriteRect {
                origin: [0; 2],
                size: [16; 2],
            },
            swatch(0),
            swatch(1),
            swatch(2),
            swatch(3),
        ],
    )
}

/// A row covering the output pixels `x0..x1`, `y0..y1` at one pixel per world unit
/// about the view's centre, with the frame's pivot at its top left.
pub(crate) fn block(frame: u32, [x0, y0]: [u32; 2], [x1, y1]: [u32; 2], texels: u32) -> SpriteRow {
    let [width, height] = EXTENT.map(f64::from);
    SpriteRow {
        scale: [
            (x1 - x0) as f32 / texels as f32,
            (y1 - y0) as f32 / texels as f32,
        ],
        ..SpriteRow::new(
            frame,
            [f64::from(x0) - width / 2.0, height / 2.0 - f64::from(y0)],
        )
    }
}

/// Where each row of the test scene lies, in output pixels.
pub(crate) const RED_AT: [[u32; 2]; 2] = [[4, 4], [16, 16]];
pub(crate) const BLUE_AT: [[u32; 2]; 2] = [[20, 4], [32, 16]];
pub(crate) const CARD_AT: [[u32; 2]; 2] = [[40, 4], [72, 36]];
pub(crate) const UNLIT_AT: [[u32; 2]; 2] = [[4, 40], [16, 52]];
pub(crate) const GLOW_AT: [[u32; 2]; 2] = [[20, 40], [32, 52]];
/// The open background where lights fall.
pub(crate) const LIGHT_PIXEL: [u32; 2] = [104, 32];

/// The scene's rows: the background, two opaque sprites with a gap, the card at
/// twice its size, an unlit red sprite and an unlit additive blue one.
pub(crate) fn rows() -> Vec<SpriteRow> {
    let [width, height] = EXTENT;
    let mut background = block(BACKGROUND_FRAME, [0, 0], [width, height], 1);
    background.layer = -1;
    let mut unlit = block(RED_FRAME, UNLIT_AT[0], UNLIT_AT[1], 1);
    unlit.unlit = 1.0;
    let mut glow = block(BLUE_FRAME, GLOW_AT[0], GLOW_AT[1], 1);
    glow.unlit = 1.0;
    glow.additive = 1.0;
    vec![
        background,
        block(RED_FRAME, RED_AT[0], RED_AT[1], 1),
        block(BLUE_FRAME, BLUE_AT[0], BLUE_AT[1], 1),
        block(CARD, CARD_AT[0], CARD_AT[1], 16),
        unlit,
        glow,
    ]
}

/// The world place of an output pixel's centre, for a view at `centre` and `ppu`.
pub(crate) fn world([x, y]: [u32; 2], centre: [f64; 2], ppu: f64) -> [f64; 2] {
    let [width, height] = EXTENT.map(f64::from);
    [
        centre[0] + (f64::from(x) + 0.5 - width / 2.0) / ppu,
        centre[1] + (height / 2.0 - f64::from(y) - 0.5) / ppu,
    ]
}

/// A light centred on an output pixel at one pixel per unit about the origin.
pub(crate) fn light_at(pixel: [u32; 2], colour: [f32; 3], radius: f32, inner: f32) -> SpriteLight {
    SpriteLight {
        inner,
        ..SpriteLight::point(world(pixel, [0.0; 2], 1.0), colour, radius)
    }
}

/// A 2D scene source that gives each picture its ambient colour and lights.
#[derive(Clone)]
pub(crate) struct Lit {
    pub(crate) base: fixture::Scene,
    pub(crate) ambient: [f32; 3],
    pub(crate) lights: Vec<SpriteLight>,
}

impl Lit {
    pub(crate) fn new(ambient: [f32; 3], lights: Vec<SpriteLight>) -> Self {
        Self {
            base: fixture::Scene::new(rows(), 1),
            ambient,
            lights,
        }
    }
}

impl SceneSource<SourceTick> for Lit {
    fn extract(&self, into: &mut RenderExtractor, page: &SourceTick) -> ExtractReport {
        self.base.extract(into, page)
    }
    fn frame(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
        lighting: Option<FrameLighting>,
    ) -> Result<SceneFrame, FrameError> {
        self.base.frame(source, alpha, extent, lighting)
    }
    fn extract_sprites(&self, sink: &mut SpriteSink<'_>, page: &SourceTick) {
        self.base.extract_sprites(sink, page);
    }
    fn sprites(
        &self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<SpriteFrame<'_>, FrameError> {
        self.base.sprites(source, alpha, extent)
    }
    fn sprite_picture(
        &mut self,
        source: SourceTick,
        alpha: f32,
        extent: [u32; 2],
    ) -> Result<SpritePicture<'_>, FrameError> {
        Ok(SpritePicture {
            frame: self.base.sprites(source, alpha, extent)?,
            changes: &[],
            lighting: SpritePictureLighting {
                ambient: self.ambient,
                lights: &self.lights,
            },
            shader: thrum_render::sprite::SpritePictureShader::default(),
        })
    }
}

#[expect(
    clippy::unnecessary_wraps,
    reason = "the scene's declaration is optional; these proofs declare it"
)]
pub(crate) fn lighting(sharp: bool) -> Option<SpriteLighting> {
    Some(SpriteLighting {
        sharp,
        ..SpriteLighting::default()
    })
}

pub(crate) fn scene(lighting: Option<SpriteLighting>) -> SpriteScene {
    let mut scene = SpriteScene::new(sheet(), 32);
    scene.set_lighting(lighting);
    scene
}

pub(crate) fn host(
    caps: &thrum_render::capabilities::DeviceCapabilities,
    queue: &wgpu::Queue,
    source: Lit,
    lighting: Option<SpriteLighting>,
    format: wgpu::TextureFormat,
) -> LitHost {
    host_at(caps, queue, EXTENT, source, scene(lighting), format)
}

pub(crate) fn host_at(
    caps: &thrum_render::capabilities::DeviceCapabilities,
    queue: &wgpu::Queue,
    extent: [u32; 2],
    source: Lit,
    scene: SpriteScene,
    format: wgpu::TextureFormat,
) -> LitHost {
    watch_device(caps.site());
    pollster::block_on(FrameHost::new_2d(
        caps,
        queue,
        FrameConfig {
            render_extent: extent,
            surface: Some(thrum_render::present::SurfaceProfile { extent, format }),
        },
        fixture::World::default(),
        source,
        scene,
        SpriteSceneRequests::default(),
    ))
    .expect("prepare the lit sprite scene")
}

/// Device errors that reached no error scope, from every device a lit host was prepared on.
static DEVICE_ERRORS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

/// Record `device`'s uncaptured errors (an invalid object anywhere a lit host creates one)
/// for [`assert_no_device_error`]. wgpu would otherwise log them and carry on.
pub(crate) fn watch_device(device: &wgpu::Device) {
    device.on_uncaptured_error(std::sync::Arc::new(|error: wgpu::Error| {
        DEVICE_ERRORS
            .lock()
            .expect("device error record")
            .push(error.to_string());
    }));
}

/// Fails when any watched device recorded an uncaptured error since the last call.
pub(crate) fn assert_no_device_error(what: &str) {
    let errors = std::mem::take(&mut *DEVICE_ERRORS.lock().expect("device error record"));
    assert!(
        errors.is_empty(),
        "{what}: uncaptured device errors {errors:#?}"
    );
}

/// The submitted 8-bit display image.
pub(crate) struct Codes(pub(crate) Vec<u8>);

impl Codes {
    pub(crate) fn at(&self, [x, y]: [u32; 2]) -> [u8; 3] {
        let start = ((y * EXTENT[0] + x) * 4) as usize;
        [self.0[start], self.0[start + 1], self.0[start + 2]]
    }
}

pub(crate) fn codes(host: &mut LitHost, device: &wgpu::Device) -> Codes {
    let image = fixture::capture(host, device, EXTENT, CaptureSource::Sdr);
    Codes(image.rgba)
}

/// The scene-linear target the 8-bit transfer reads.
pub(crate) fn linear(host: &mut LitHost, device: &wgpu::Device) -> Vec<[f64; 3]> {
    let image = fixture::capture(host, device, EXTENT, CaptureSource::SceneLinear);
    image
        .rgba
        .as_chunks::<8>()
        .0
        .iter()
        .map(|bytes| {
            std::array::from_fn(|channel| {
                let start = channel * 2;
                f64::from(half::f16::from_le_bytes([bytes[start], bytes[start + 1]]).to_f32())
            })
        })
        .collect()
}

pub(crate) fn decode(code: u8) -> f64 {
    let code = f64::from(code) / 255.0;
    if code <= 0.04045 {
        code / 12.92
    } else {
        ((code + 0.055) / 1.055).powf(2.4)
    }
}

/// The unrounded 8-bit code of a scene-linear value.
pub(crate) fn encode(linear: f64) -> f64 {
    let channel = linear.clamp(0.0, 1.0);
    255.0
        * if channel <= 0.003_130_8 {
            12.92 * channel
        } else {
            1.055 * channel.powf(1.0 / 2.4) - 0.055
        }
}

fn falloff(at: f64, inner: f64, outer: f64) -> f64 {
    let t = ((at - inner) / (outer - inner).max(1e-6)).clamp(0.0, 1.0);
    let s = 1.0 - t * t;
    s * s
}

/// Mechanism 10's value of one light at a world place: full colour within the inner
/// radius, falling smoothly to zero at the radius, and for a cone, the same fall
/// across the outer half of its half angle.
pub(crate) fn light_value(light: &SpriteLight, at: [f64; 2]) -> [f64; 3] {
    let offset = [at[0] - light.position[0], at[1] - light.position[1]];
    let distance = offset[0].hypot(offset[1]);
    let mut value = falloff(distance, f64::from(light.inner), f64::from(light.radius));
    if let Some(cone) = light.cone
        && distance > 0.0
    {
        let axis = f64::from(cone.direction);
        let cos = (offset[0] * axis.cos() + offset[1] * axis.sin()) / distance;
        let angle = cos.clamp(-1.0, 1.0).acos();
        let half = 0.5 * f64::from(cone.angle);
        value *= falloff(
            angle,
            f64::from(thrum_render::sprite::CONE_FULL_FRACTION) * half,
            half,
        );
    }
    light.colour.map(|channel| f64::from(channel) * value)
}

/// The expected code of an opaque colour lit by the ambient colour and `lights` at `at`.
pub(crate) fn expected(
    colour: [u8; 4],
    ambient: [f32; 3],
    lights: &[SpriteLight],
    at: [f64; 2],
) -> [f64; 3] {
    let mut light = ambient.map(f64::from);
    for each in lights {
        let value = light_value(each, at);
        for channel in 0..3 {
            light[channel] += value[channel];
        }
    }
    std::array::from_fn(|channel| encode(decode(colour[channel]) * light[channel]))
}

#[track_caller]
pub(crate) fn assert_within_a_code(label: &str, actual: [u8; 3], expected: [f64; 3]) {
    for channel in 0..3 {
        assert!(
            (f64::from(actual[channel]) - expected[channel]).abs() <= 1.0,
            "{label}: read {actual:?}, mechanism 10 gives {expected:?}"
        );
    }
}
