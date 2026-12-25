//! What drew a pixel of a picture.
//!
//! A pick draws one frame's own work again over one pixel, after the frame is submitted and before
//! anything it read has changed, and keeps what each thing did there. The draws use the frame's own
//! pipelines, buffers and bindings, so a leaf that the wind bends, a skin, a dissolving edge and the
//! hole a texture cuts all answer as they were drawn. A frame that nobody asks about records nothing.
//!
//! Solid things are told apart with an occlusion query each, in the order the frame draws them: the
//! last one that passed the depth test is the one that shows. Things that can be seen through are
//! drawn alone, so that what each covers and adds is known.

use std::sync::Arc;

use crate::contribution::ShadowBounds;

/// The most things in front of one another that a pick draws alone, the nearest first.
pub const MOST_LAYERS: usize = 64;

pub(crate) mod probe;
pub(crate) mod taken;

/// Queries one query set may hold, on every backend.
pub(crate) const QUERIES: usize = 4096;

/// One thing of a picture, by the number that whoever listed it gave it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Thing {
    /// Nothing the scene lists: its sky, or its background colour.
    Sky,
    /// A row of the scene's instance table, by its slot.
    Instance(u32),
    /// A thing that a [contribution](crate::contribution::SceneContribution) numbers itself.
    Piece {
        /// The system that draws it, as its passes are named in a frame's costs.
        system: &'static str,
        /// The contribution's own number for it.
        key: u64,
        /// Which part of it, where it has several.
        part: u32,
    },
    /// Everything that one system draws in one pass.
    System(Arc<str>),
    /// A sprite row that is kept from frame to frame, by its slot.
    Sprite(u32),
    /// A sprite row of this frame alone, by its place in the frame's list.
    Listed(u32),
    /// A row of the interface, by its place in the paint list.
    Interface(u32),
}

/// One thing at the pixel, and what it does there.
#[derive(Clone, Debug, PartialEq)]
pub struct PickedThing {
    /// What it is.
    pub thing: Thing,
    /// How much of what is behind it this hides, from 0 to 1. A glow hides nothing.
    pub covers: f32,
    /// How much of the pixel is this thing, from 0 to 1, after everything in front of it.
    pub shows: f32,
    /// Its share of the pixel's light, from 0 to 1. A black thing has none.
    pub light: f32,
    /// The box it fills on the picture, in pixels: left, top, right and bottom.
    pub bounds: Option<[f32; 4]>,
}

/// A question about one pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PickAsk {
    /// The asker's own number for it, which the answer carries.
    pub id: u64,
    /// Pixels from the left and the top of the picture.
    pub pixel: [u32; 2],
    /// How many of the interface's rows are the picture's own, from the first on. Those after them
    /// are a tool's marks, and are looked through. `None` when all are the picture's.
    pub interface: Option<u32>,
}

/// What one frame drew at a pixel.
#[derive(Clone, Debug, PartialEq)]
pub struct Picked {
    /// The question.
    pub ask: PickAsk,
    /// The tick of the frame that was asked.
    pub source: crate::extract::SourceTick,
    /// The number of the submission that drew it.
    pub submission: u64,
    /// The size of that picture.
    pub extent: [u32; 2],
    /// The things there, the front one first.
    pub things: Vec<PickedThing>,
    /// Where the solid thing's surface is in the world, in a 3D scene.
    pub at: Option<[f64; 3]>,
    /// More things lie over one another here than a pick looks at.
    pub cut: bool,
}

impl Picked {
    /// Have each box hold the pixel that its thing was found at. A box is of a thing as its rows
    /// place it, and a shader may have bent it out of there.
    pub(crate) fn hold_pixel(&mut self) {
        let [x, y] = self.ask.pixel.map(|side| side as f32);
        for bounds in self
            .things
            .iter_mut()
            .filter_map(|thing| thing.bounds.as_mut())
        {
            *bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x + 1.0),
                bounds[3].max(y + 1.0),
            ];
        }
    }
}

/// Where a pick looks.
#[derive(Clone, Copy, Debug)]
pub struct PickView {
    /// World to a clip space that holds nothing but the pixel, with a little round it.
    pub pixel: [[f32; 4]; 4],
    /// World to the clip space of the whole picture.
    pub view_proj: [[f32; 4]; 4],
}

impl PickView {
    /// A view of one output pixel of a picture.
    pub(crate) fn new(
        view_proj: [[f32; 4]; 4],
        [x, y]: [u32; 2],
        [width, height]: [u32; 2],
    ) -> Self {
        // Two pixels to each side leave room for rounding and for an outline.
        const ROUND: f32 = 2.5;
        let [centre, zoom] = ndc([x, y], [width, height]);
        let clip = glam::Mat4::from_cols(
            glam::Vec4::new(zoom[0] / ROUND, 0.0, 0.0, 0.0),
            glam::Vec4::new(0.0, zoom[1] / ROUND, 0.0, 0.0),
            glam::Vec4::Z,
            glam::Vec4::new(
                -centre[0] * zoom[0] / ROUND,
                -centre[1] * zoom[1] / ROUND,
                0.0,
                1.0,
            ),
        );
        let view = glam::Mat4::from_cols_array_2d(&view_proj);
        Self {
            pixel: (clip * view).to_cols_array_2d(),
            view_proj,
        }
    }

    /// Whether any of a box in the world may be on the pixel.
    #[must_use]
    pub fn reaches(&self, bounds: ShadowBounds) -> bool {
        bounds.overlaps_clip(self.pixel)
    }

    /// Whether the pixel is inside a flat shape in the world, or so near its edge that its own
    /// drawing has to say. A shape that comes behind the camera may always be on it.
    #[must_use]
    pub fn inside(&self, corners: &[[f32; 3]]) -> bool {
        let view = glam::Mat4::from_cols_array_2d(&self.pixel);
        let mut low = [f32::INFINITY; 2];
        let mut high = [f32::NEG_INFINITY; 2];
        for &corner in corners {
            let clip = view * glam::Vec3::from_array(corner).extend(1.0);
            if clip.w <= 0.0 {
                return true;
            }
            for axis in 0..2 {
                low[axis] = low[axis].min(clip[axis] / clip.w);
                high[axis] = high[axis].max(clip[axis] / clip.w);
            }
        }
        (0..2).all(|axis| low[axis] <= 1.0 && high[axis] >= -1.0)
    }
}

/// An output pixel's centre in normalized device coordinates, and pixels to a unit of them.
pub(crate) fn ndc([x, y]: [u32; 2], [width, height]: [u32; 2]) -> [[f32; 2]; 2] {
    let (width, height) = (width as f32, height as f32);
    [
        [
            (x as f32 + 0.5) / width * 2.0 - 1.0,
            1.0 - (y as f32 + 0.5) / height * 2.0,
        ],
        [width, height],
    ]
}

/// The pixel of a picture of another size that a pixel's middle is on.
pub(crate) fn across(pixel: [u32; 2], from: [u32; 2], to: [u32; 2]) -> [u32; 2] {
    std::array::from_fn(|axis| {
        let [pixel, from, to] = [pixel[axis], from[axis].max(1), to[axis]].map(u64::from);
        let there = (2 * pixel + 1) * to / (2 * from);
        u32::try_from(there.min(to.saturating_sub(1))).unwrap_or(0)
    })
}

/// The box that world bounds fill on a picture of `extent` pixels.
pub(crate) fn screen_box(
    view_proj: [[f32; 4]; 4],
    corners: impl IntoIterator<Item = [f32; 3]>,
    [width, height]: [u32; 2],
) -> Option<[f32; 4]> {
    let view = glam::Mat4::from_cols_array_2d(&view_proj);
    let mut whole = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for corner in corners {
        let clip = view * glam::Vec3::from_array(corner).extend(1.0);
        // A corner behind the camera has no place on the picture, so the box reaches the edge.
        let [x, y] = if clip.w > 1e-4 {
            [clip.x / clip.w, clip.y / clip.w]
        } else {
            [clip.x.signum() * 2.0, clip.y.signum() * 2.0]
        };
        let at = [
            x.midpoint(1.0) * width as f32,
            (-y).midpoint(1.0) * height as f32,
        ];
        whole = [
            whole[0].min(at[0]),
            whole[1].min(at[1]),
            whole[2].max(at[0]),
            whole[3].max(at[1]),
        ];
    }
    whole[0].is_finite().then_some(whole)
}

/// The eight corners of a box in the world.
pub(crate) fn box_corners(bounds: ShadowBounds) -> [[f32; 3]; 8] {
    let ends = bounds.corners();
    std::array::from_fn(|corner| std::array::from_fn(|axis| ends[corner >> axis & 1][axis]))
}

/// The forward pass of a pick, in which each thing is drawn between the ends of its own query.
///
/// Bind and draw as [`SceneContribution::draw`](crate::contribution::SceneContribution::draw) does,
/// but give each thing its own [`Self::thing`]. The scene is drawn over a single pixel, so a thing
/// that cannot [reach](PickView::reaches) it may be left out. A scene with more things than a query
/// set holds is walked again for the rest, so the walk must be the same each time.
pub struct PickPass<'a, 'p> {
    pub(crate) pass: &'a mut wgpu::RenderPass<'p>,
    pub(crate) view: PickView,
    /// The things that have a query, in the order they are drawn.
    pub(crate) things: Vec<Thing>,
    pub(crate) seen: usize,
    pub(crate) from: usize,
}

impl<'p> PickPass<'_, 'p> {
    /// The pass, to bind what the next things share.
    pub fn pass(&mut self) -> &mut wgpu::RenderPass<'p> {
        self.pass
    }

    /// Where the pick looks.
    #[must_use]
    pub const fn view(&self) -> &PickView {
        &self.view
    }

    /// Draw one thing.
    pub fn thing(&mut self, thing: Thing, draw: impl FnOnce(&mut wgpu::RenderPass<'p>)) {
        let at = self.seen;
        self.seen += 1;
        if at < self.from || self.things.len() == QUERIES {
            return;
        }
        let query = u32::try_from(self.things.len()).unwrap_or(0);
        self.pass.begin_occlusion_query(query);
        draw(self.pass);
        self.pass.end_occlusion_query();
        self.things.push(thing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> [[f32; 4]; 4] {
        (glam::camera::rh::proj::directx::perspective_infinite_reverse(1.0, 2.0, 0.1)
            * glam::camera::rh::view::look_at_mat4(
                glam::Vec3::new(0.0, 0.0, 10.0),
                glam::Vec3::ZERO,
                glam::Vec3::Y,
            ))
        .to_cols_array_2d()
    }

    #[test]
    fn a_pixel_keeps_its_place_on_a_picture_of_another_size() {
        assert_eq!(across([7, 5], [80, 60], [80, 60]), [7, 5]);
        assert_eq!(across([79, 0], [80, 60], [40, 30]), [39, 0]);
        assert_eq!(across([10, 10], [40, 30], [80, 60]), [21, 21]);
    }

    #[test]
    fn a_pixel_reaches_only_what_may_be_on_it() {
        let extent = [800, 400];
        let small =
            |x: f32| ShadowBounds::new([x - 0.1, -0.1, -0.1], [x + 0.1, 0.1, 0.1]).expect("a box");
        let middle = PickView::new(camera(), [400, 200], extent);
        assert!(middle.reaches(small(0.0)));
        assert!(!middle.reaches(small(1.0)));
        let [left, top, right, bottom] =
            screen_box(camera(), box_corners(small(1.0)), extent).expect("in view");
        assert!(left > 400.0 && right > left && top < 200.0 && bottom > 200.0);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a pixel of the picture"
        )]
        let pixel = [f32::midpoint(left, right) as u32, 200];
        let there = PickView::new(camera(), pixel, extent);
        assert!(there.reaches(small(1.0)) && !there.reaches(small(0.0)));
        let sheet = |x: f32| [[x - 0.1, -0.1, 0.0], [x + 0.1, -0.1, 0.0], [x, 0.1, 0.0]];
        assert!(there.inside(&sheet(1.0)) && !there.inside(&sheet(0.0)));
    }
}
