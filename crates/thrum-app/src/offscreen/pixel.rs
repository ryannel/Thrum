//! Why a pixel looks as it does.
//!
//! The answer is measured on the running scene with its clock held: the colour the display gets,
//! the light and depth behind it, and then the same pixel with one part of the picture left out at
//! a time. The difference is what that part does there. The scene is measured whole again at the
//! end, settled as it was for the parts, so the parts are compared with that measurement and the
//! answer also says how much the pixel moves by itself.

use std::{
    error::Error,
    fmt,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thrum_render::{
    error::RenderError,
    look::Look,
    pick::{PickAsk, Picked, Thing},
    runtime::{
        CaptureLimits, FrameError, FrameSample, PicturePart, SceneKind, SubmittedExposure,
        SubmittedImage,
    },
    synthetic::{CaptureSource, JITTER_FRAMES, SurfacePoint},
};

use super::{Offscreen, OffscreenError};
use crate::{Game, sky::SETTLE_FRAMES};

/// How long one frame may take to come back from the GPU.
const FRAME_WAIT: Duration = Duration::from_secs(10);
/// How long a scene may take to have its own materials back after it was prepared again.
pub(crate) const RESTORE_WAIT: Duration = Duration::from_secs(30);
/// The least share of its light that a part has to change a pixel by to be named.
const LEAST_EFFECT: f32 = 0.02;
/// The least a part has to change the displayed colour by, in codes over the three channels.
const LEAST_CODES: u32 = 6;
/// How many times further than the pixel moves by itself an effect has to go to be sure.
const SURE: f32 = 3.0;
/// Capture sessions of this module, apart from the pictures a caller numbers from one.
const SESSION: u64 = 1 << 32;

/// Frames a still picture of `look` takes to settle after a change.
#[must_use]
pub fn settle_frames(look: &Look) -> u32 {
    if look.builds_up_over_frames() {
        SETTLE_FRAMES
    } else {
        0
    }
}

/// Why a pixel has no answer.
#[derive(Debug)]
pub enum PixelError {
    /// The pixel is not in the picture.
    Outside {
        /// The pixel asked about.
        pixel: [u32; 2],
        /// The picture's pixels across and down.
        extent: [u32; 2],
    },
    /// Sprites have no light, exposure or depth to answer with.
    TwoD,
    /// The renderer cannot take the reading.
    Unreadable(FrameError),
    /// The scene can no longer be drawn.
    Host(OffscreenError),
}

impl fmt::Display for PixelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Outside {
                pixel: [x, y],
                extent: [width, height],
            } => write!(
                formatter,
                "pixel {x}, {y} is outside the {width}x{height} picture"
            ),
            Self::TwoD => formatter.write_str(
                "a 2D game's pixel has no scene light, exposure or depth: its sprites say what is \
                 drawn there",
            ),
            Self::Unreadable(error) => error.fmt(formatter),
            Self::Host(error) => error.fmt(formatter),
        }
    }
}

impl Error for PixelError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Unreadable(error) => Some(error),
            Self::Host(error) => Some(error),
            Self::Outside { .. } | Self::TwoD => None,
        }
    }
}

impl From<OffscreenError> for PixelError {
    fn from(error: OffscreenError) -> Self {
        Self::Host(error)
    }
}

/// One pixel, read with every part of the picture as it is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Reading {
    /// Colour the display gets, as sRGB codes.
    displayed: [u8; 3],
    /// Light behind it, in candela per square metre.
    light: [f32; 3],
    exposure: SubmittedExposure,
    /// Where the scene pixel is, and of how many.
    scene_pixel: [u32; 2],
    scene_extent: [u32; 2],
    surface: Option<SurfacePoint>,
}

impl Reading {
    fn luminance(&self) -> f32 {
        let [red, green, blue] = self.light;
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    }

    fn colours(&self) -> Value {
        json!({
            "displayed": {"srgb": self.displayed, "hex": hex(self.displayed)},
            "light": {"rgb": self.light, "luminance": self.luminance()},
        })
    }
}

fn hex([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// What one part of the picture does at the pixel.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    part: PicturePart,
    /// The pixel without it, or why that cannot be seen.
    without: Result<Reading, String>,
}

/// One pixel of the settled picture, and what each part of it does there.
#[derive(Clone, Debug, PartialEq)]
pub struct ExplainedPixel {
    pixel: [u32; 2],
    extent: [u32; 2],
    whole: Reading,
    /// The same measurement after every part was put back, which the parts are compared with.
    again: Option<Reading>,
    parts: Vec<Part>,
    /// What drew it, the front thing first.
    identity: Value,
}

/// How one light compares with another, as a tool reports it.
fn ratio(without: f32, whole: f32) -> Option<f32> {
    (whole > 0.0).then(|| without / whole)
}

/// What leaving a part out says about it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Effect {
    Nothing,
    /// The change is no larger than what this pixel does with nothing changed.
    Uncertain,
    Brightens,
    Darkens,
}

impl Effect {
    const fn name(self) -> &'static str {
        match self {
            Self::Nothing => "nothing",
            Self::Uncertain => "uncertain",
            Self::Brightens => "brightens",
            Self::Darkens => "darkens",
        }
    }

    const fn is_sure(self) -> bool {
        matches!(self, Self::Brightens | Self::Darkens)
    }

    /// A pixel that gains light or colour without the part is darkened by it.
    fn of(gain: f32, least: f32, moves: f32) -> Self {
        if gain.abs() <= least {
            Self::Nothing
        } else if gain.abs() <= moves * SURE {
            Self::Uncertain
        } else if gain > 0.0 {
            Self::Darkens
        } else {
            Self::Brightens
        }
    }
}

impl ExplainedPixel {
    /// The whole picture's reading that was taken as the parts' were.
    fn base(&self) -> &Reading {
        self.again.as_ref().unwrap_or(&self.whole)
    }

    /// Other readings of the pixel with nothing changed. Bloom joins after the light is read, so the
    /// light without it is one more.
    fn unchanged(&self) -> impl Iterator<Item = &Reading> {
        let bloom = self
            .parts
            .iter()
            .find(|part| part.part == PicturePart::Bloom);
        std::iter::once(&self.whole).chain(bloom.and_then(|bloom| bloom.without.as_ref().ok()))
    }

    /// How far the pixel moves with nothing changed, as a share of its light.
    fn drift(&self) -> f32 {
        self.unchanged()
            .filter_map(|same| ratio(same.luminance(), self.base().luminance()))
            .map(|ratio| (ratio - 1.0).abs())
            .fold(0.0, f32::max)
    }

    /// What bloom does to the displayed colour, which is all that it changes.
    fn shown_effect(&self, without: &Reading) -> Effect {
        let codes = |reading: &Reading| -> i32 {
            reading.displayed.iter().map(|code| i32::from(*code)).sum()
        };
        let gain = |reading: &Reading| (codes(reading) - codes(self.base())) as f32;
        Effect::of(gain(without), LEAST_CODES as f32, gain(&self.whole).abs())
    }

    fn effect(&self, part: PicturePart, without: &Reading) -> (Option<f32>, Effect) {
        let ratio = ratio(without.luminance(), self.base().luminance());
        if part == PicturePart::Bloom {
            return (ratio, self.shown_effect(without));
        }
        let effect = match ratio {
            Some(ratio) => Effect::of(ratio - 1.0, LEAST_EFFECT, self.drift()),
            None if without.luminance() > 0.0 => Effect::Darkens,
            None => Effect::Nothing,
        };
        (ratio, effect)
    }

    /// The largest effect in one sentence.
    fn sentence(&self) -> String {
        let shown = self
            .parts
            .iter()
            .filter_map(|part| Some((part.part, part.without.as_ref().ok()?)))
            .filter(|(part, without)| self.effect(*part, without).1.is_sure());
        let strength = |part: PicturePart, without: &Reading| match self.effect(part, without).0 {
            // Bloom changes the colour and not the light, so it is the answer only when it is alone.
            _ if part == PicturePart::Bloom => 0.0,
            Some(ratio) if ratio > 0.0 => ratio.ln().abs(),
            _ => f32::INFINITY,
        };
        let largest = shown
            .max_by(|left, right| strength(left.0, left.1).total_cmp(&strength(right.0, right.1)));
        match largest {
            None if self.parts.is_empty() => {
                "The picture was read whole, with nothing left out.".into()
            }
            None => {
                let unsure: Vec<_> = self
                    .parts
                    .iter()
                    .filter(|part| {
                        part.without.as_ref().is_ok_and(|without| {
                            self.effect(part.part, without).1 == Effect::Uncertain
                        })
                    })
                    .map(|part| part.part.name())
                    .collect();
                if unsure.is_empty() {
                    "None of the parts that can be left out changes this pixel.".into()
                } else {
                    format!(
                        "No part clearly changes this pixel. What {} may do is no more than it \
                         moves by itself.",
                        unsure.join(", ")
                    )
                }
            }
            Some((PicturePart::Bloom, without)) => format!(
                "Only bloom changes this pixel: without it the pixel shows {}.",
                hex(without.displayed)
            ),
            Some((part, without)) => {
                let (light, part) = (self.effect(part, without).0, part.name());
                match light {
                    Some(ratio) => format!(
                        "The largest effect here is {part}: without it this pixel has {ratio:.2} \
                         times the light."
                    ),
                    None => format!(
                        "The largest effect here is {part}: with it this pixel has no light."
                    ),
                }
            }
        }
    }

    /// The answer as the tools show it.
    #[must_use]
    pub fn report(&self) -> Value {
        let whole = &self.whole;
        let mut document = whole.colours();
        document["pixel"] = json!(self.pixel);
        document["extent"] = json!(self.extent);
        document["scene"] = json!({"pixel": whole.scene_pixel, "extent": whole.scene_extent});
        document["exposure"] = json!({
            "ev100": whole.exposure.ev100,
            "gain": whole.exposure.gain * whole.exposure.storage_scale,
            "metered_lux": whole.exposure.illuminance,
        });
        document["units"] = json!({
            "light": "cd/m2, linear Rec. 709, before exposure and the display curve",
            "gain": "what the display curve multiplies light by",
            "world": "metres",
            "distance": "metres from the camera",
            "depth": "one at the near plane, towards zero far away",
        });
        document["surface"] = match whole.surface {
            Some(surface) => json!({
                "opaque": true, "depth": surface.depth, "distance": surface.distance, "world": surface.world,
                "of": "the nearest opaque surface; water, cloud and glass in front of it are not in \
                       the depth",
            }),
            None => json!({
                "opaque": false,
                "reason": "nothing opaque was drawn here: the pixel shows sky, or water or cloud \
                           with sky behind",
            }),
        };
        document["identity"] = self.identity.clone();
        document["says"] = self.sentence().into();
        document["parts"] = self
            .parts
            .iter()
            .map(|part| {
                let mut row = json!({"part": part.part.name()});
                match &part.without {
                    Ok(without) => {
                        let (ratio, effect) = self.effect(part.part, without);
                        row["effect"] = effect.name().into();
                        row["light_without"] = json!(ratio);
                        row["without"] = without.colours();
                    }
                    Err(reason) => {
                        row["effect"] = Value::Null;
                        row["reason"] = reason.as_str().into();
                    }
                }
                row
            })
            .collect();
        if !self.parts.is_empty() {
            document["drift"] = self.drift().into();
            document["not_separable"] = json!([{
                "parts": ["air and fog", "clouds", "water", "the Sun and sky's own light"],
                "reason": "the scene's own settings hold these: change one, then ask again",
            }]);
        }
        document
    }
}

/// The pixel of a picture `to` pixels large that shows what `pixel` does in one of `from`.
fn scaled(pixel: [u32; 2], from: [u32; 2], to: [u32; 2]) -> [u32; 2] {
    std::array::from_fn(|axis| {
        let at = (u64::from(pixel[axis]) * 2 + 1) * u64::from(to[axis])
            / (u64::from(from[axis]).max(1) * 2);
        u32::try_from(at)
            .unwrap_or(u32::MAX)
            .min(to[axis].saturating_sub(1))
    })
}

/// What drew a pixel of an engine scene, as the tools show it: which row of the scene, or which of
/// the systems that add to it.
#[must_use]
pub fn identity(picked: &Picked) -> Value {
    let share = |value: f32| (f64::from(value) * 100.0).round() / 100.0;
    let things: Vec<_> = picked
        .things
        .iter()
        .map(|thing| {
            let mut row = match &thing.thing {
                Thing::Sky => json!({"kind": "sky"}),
                Thing::Instance(slot) => json!({"kind": "object", "instance": slot}),
                Thing::Piece { system, key, part } => {
                    json!({"kind": "scenery", "system": system, "piece": key, "part": part})
                }
                Thing::System(system) => json!({"kind": "scenery", "system": &**system}),
                Thing::Sprite(slot) => json!({"kind": "sprite", "slot": slot}),
                Thing::Listed(row) => json!({"kind": "sprite", "row": row}),
                Thing::Interface(row) => json!({"kind": "interface", "row": row}),
            };
            row["covers"] = json!(share(thing.covers));
            row["shows"] = json!(share(thing.shows));
            if let Some(bounds) = thing.bounds {
                row["box"] = json!(bounds.map(f32::round));
            }
            row
        })
        .collect();
    let mut told = json!({"known": !things.is_empty(), "things": things});
    if let Some(at) = picked.at {
        told["at"] = json!(at);
    }
    told
}

impl<G: Game> Offscreen<G> {
    /// Say what drew the output's pixel `pixel`, on one more picture at `now`.
    ///
    /// # Errors
    /// Refuses a pixel outside the picture, and returns the failure to draw.
    pub fn pick_pixel(&mut self, pixel: [u32; 2], now: Duration) -> Result<Picked, PixelError> {
        let started = Instant::now();
        self.host.ask_pick(PickAsk { id: SESSION, pixel });
        loop {
            self.draw_at(now)?;
            if let Some(answer) = self.host.take_pick() {
                return answer.map_err(|error| match error {
                    RenderError::NoSuchPixel { pixel, extent } => {
                        PixelError::Outside { pixel, extent }
                    }
                    error => PixelError::Unreadable(FrameError::Render(error)),
                });
            }
            if started.elapsed() > FRAME_WAIT {
                return Err(PixelError::Unreadable(FrameError::InvalidState(
                    "the pixel's things were not read back",
                )));
            }
        }
    }

    /// Submit one frame at `now`, wait until the GPU has finished it and return the samples that
    /// came back, whose timestamps may be a frame behind.
    ///
    /// # Errors
    /// Returns the ordinary world or render failure, or a frame that never finishes.
    pub fn draw_at(&mut self, now: Duration) -> Result<Vec<FrameSample>, OffscreenError> {
        self.step_at(now)?;
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(FRAME_WAIT),
            })
            .map_err(|error| {
                OffscreenError::Frame(FrameError::gpu("offscreen frame wait", error))
            })?;
        let mut samples = Vec::new();
        let started = Instant::now();
        loop {
            while let Some(sample) = self.completed().map_err(OffscreenError::Frame)? {
                samples.push(sample);
            }
            if self.pending_frames() == 0 {
                return Ok(samples);
            }
            if started.elapsed() > FRAME_WAIT {
                return Err(OffscreenError::Frame(FrameError::InvalidState(
                    "the frame's GPU slot did not retire",
                )));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Say why the output's pixel `pixel` looks as it does, with the scene's clock held at `now`.
    ///
    /// `settle` is how many frames its picture takes to settle after a change. With `parts` every
    /// [`PicturePart`] the scene draws is left out in turn, which takes a second or more, so `told`
    /// hears which one before every frame. The scene ends as it was, with new frame histories.
    ///
    /// # Errors
    /// Refuses a pixel outside the picture and a 2D scene, and returns the failure to draw.
    pub fn explain_pixel(
        &mut self,
        pixel: [u32; 2],
        now: Duration,
        settle: u32,
        parts: bool,
        told: &mut dyn FnMut(&str),
    ) -> Result<ExplainedPixel, PixelError> {
        if pixel[0] >= self.extent[0] || pixel[1] >= self.extent[1] {
            return Err(PixelError::Outside {
                pixel,
                extent: self.extent,
            });
        }
        if self.host.scene_kind() == SceneKind::TwoD {
            return Err(PixelError::TwoD);
        }
        let identity = identity(&self.pick_pixel(pixel, now)?);
        let whole = self.read_pixel(pixel, now, settle)?;
        let mut explained = ExplainedPixel {
            pixel,
            extent: self.extent,
            whole,
            again: None,
            parts: Vec::new(),
            identity,
        };
        if !parts {
            return Ok(explained);
        }
        let parts = self.read_parts(pixel, now, settle, told);
        // However the reading went, the scene is whole again.
        self.host.leave_out(None).map_err(OffscreenError::Frame)?;
        explained.parts = parts?;
        let mut told = || told("the whole picture");
        explained.again = Some(self.settled_pixel(pixel, now, settle, &mut told)?);
        Ok(explained)
    }

    /// Read the pixel without each part in turn. The last part is still missing afterwards.
    fn read_parts(
        &mut self,
        pixel: [u32; 2],
        now: Duration,
        settle: u32,
        told: &mut dyn FnMut(&str),
    ) -> Result<Vec<Part>, PixelError> {
        let mut parts = Vec::new();
        // Asked while the scene is whole.
        let drawn = PicturePart::ALL.map(|part| (part, self.host.draws_part(part)));
        for (part, drawn) in drawn {
            let left_out = match drawn {
                Ok(()) => (self.host.leave_out(Some(part))).map_err(|error| error.to_string()),
                Err(reason) => Err(reason.to_owned()),
            };
            let without = match left_out {
                Ok(()) => Ok(self.settled_pixel(pixel, now, settle, || told(part.name()))?),
                Err(reason) => Err(reason),
            };
            parts.push(Part { part, without });
        }
        Ok(parts)
    }

    fn settled_pixel(
        &mut self,
        pixel: [u32; 2],
        now: Duration,
        settle: u32,
        mut told: impl FnMut(),
    ) -> Result<Reading, PixelError> {
        // A scene's own material is compiled again for each preparation, and a plain one stands in
        // until then, which can take seconds on a busy machine. Nothing is drawn meanwhile, so the
        // plain one leaves no trace in what builds up over frames.
        let started = Instant::now();
        while !self.host.contribution_restored() {
            if started.elapsed() > RESTORE_WAIT {
                return Err(PixelError::Unreadable(FrameError::InvalidState(
                    "the scene's materials did not come back after it was prepared again",
                )));
            }
            told();
            // This also lets the device say what became of the compilation.
            self.completed().map_err(OffscreenError::Frame)?;
            std::thread::sleep(Duration::from_millis(1));
        }
        for _ in 0..settle.max(2) {
            told();
            self.draw_at(now)?;
        }
        self.read_pixel(pixel, now, settle)
    }

    /// Read a pixel of the settled picture: its light and depth, then the colour a picture shows.
    fn read_pixel(
        &mut self,
        pixel: [u32; 2],
        now: Duration,
        settle: u32,
    ) -> Result<Reading, PixelError> {
        self.host
            .enable_depth_capture(SESSION)
            .map_err(PixelError::Unreadable)?;
        // The light is read before the frames are put together, so each frame's is one of the
        // positions a pixel is sampled at. A full sequence averages to the same light every time.
        let frames = if settle == 0 { 1 } else { JITTER_FRAMES };
        let lit = self.read_light(pixel, now, frames);
        self.host.disable_submitted_capture();
        let mut reading = lit?;
        let limits = CaptureLimits {
            staging_slots: 1,
            cpu_buffers: 1,
            ..CaptureLimits::default()
        };
        self.host
            .enable_submitted_capture_from(SESSION + 1, limits, CaptureSource::Sdr)
            .map_err(PixelError::Unreadable)?;
        let shown = self.captured(now);
        self.host.disable_submitted_capture();
        let shown = shown?;
        let [x, y] = scaled(pixel, self.extent, shown.extent);
        let at = (y as usize * shown.extent[0] as usize + x as usize) * 4;
        reading.displayed.copy_from_slice(&shown.rgba[at..at + 3]);
        Ok(reading)
    }

    fn read_light(
        &mut self,
        pixel: [u32; 2],
        now: Duration,
        frames: u32,
    ) -> Result<Reading, PixelError> {
        let unreadable = |what| PixelError::Unreadable(FrameError::InvalidState(what));
        let mut light = [0.0; 3];
        let mut last = None;
        for _ in 0..frames {
            let image = self.captured(now)?;
            let at = scaled(pixel, self.extent, image.extent);
            let read = image
                .light_at(at)
                .ok_or_else(|| unreadable("the scene's light was not read back"))?;
            for (sum, channel) in light.iter_mut().zip(read) {
                *sum += channel / frames as f32;
            }
            let depth = image
                .depth
                .as_ref()
                .ok_or_else(|| unreadable("the scene's depth was not read back"))?;
            let scene_pixel = scaled(pixel, self.extent, depth.extent);
            last = Some((
                image
                    .exposure()
                    .ok_or_else(|| unreadable("the exposure was not read back"))?,
                scene_pixel,
                depth.extent,
                depth.surface(scene_pixel),
            ));
            self.host.recycle_submitted_image(image);
        }
        let (exposure, scene_pixel, scene_extent, surface) = last.expect("several readings");
        Ok(Reading {
            displayed: [0; 3],
            light,
            exposure,
            scene_pixel,
            scene_extent,
            surface,
        })
    }

    /// Draw one frame and take the picture the enabled capture reads back from it.
    fn captured(&mut self, now: Duration) -> Result<SubmittedImage, OffscreenError> {
        self.draw_at(now)?;
        let started = Instant::now();
        loop {
            if let Some(image) = self
                .host
                .try_submitted_image()
                .map_err(OffscreenError::Frame)?
            {
                return Ok(image);
            }
            if started.elapsed() > FRAME_WAIT {
                return Err(OffscreenError::Frame(FrameError::InvalidState(
                    "the picture was not read back",
                )));
            }
            self.completed().map_err(OffscreenError::Frame)?;
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

#[cfg(test)]
mod tests;
