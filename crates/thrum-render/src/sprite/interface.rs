//! The sprite pass's output-pixel use after the display transform.

use std::{cell::Cell, collections::BTreeSet, sync::Arc, time::Duration};

use super::{
    NamedSheet, SpriteRow, SpriteScene, SpriteSheetSource, SpriteView,
    pass::{SpriteBindings, SpritePass, VIEW_BYTES},
};
use crate::{
    capabilities::DeviceCapabilities,
    error::RenderError,
    graph::{
        Access, AccessKind, CompiledPass, FrameGraph, GraphColorAttachment, PassBody, PassScope,
        PipelineKey, ResourceDescriptor, ResourceId, ResourceScope,
    },
    pass_key::{PassKey, PipelineRole},
    render_config::SCENE_FORMAT,
    runtime::Instant,
    timing::GpuTimings,
};

pub(crate) const PASS: &str = PassKey::Interface.constant_name();
pub(crate) const SDR_VIEW: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Embedded sheets in paint-list slot order and the interface's paint capacity.
#[derive(Clone, Debug)]
pub struct InterfaceConfig {
    /// Named sheets used by the paint list.
    pub sheets: Vec<NamedSheet>,
    /// Leased sheets in slot order after embedded sheets.
    pub cooked: Option<InterfaceSheets>,
    /// Maximum number of rows considered from each paint list.
    pub row_capacity: u32,
    /// Keep a page of glyphs and plates in the slot after the embedded sheets and before the cooked
    /// ones, for paint lists that carry [`PaintList::glyphs`]. Such a list may name clips and
    /// pictures with edges, and is drawn whichever publication is lent: its rows for a sheet or a
    /// frame that is not there are left out.
    pub glyphs: bool,
}

/// Indexed cooked sheets and the source that lends their views.
#[derive(Clone, Debug)]
pub struct InterfaceSheets {
    /// Manifest names in slot order after embedded sheets.
    pub names: Vec<String>,
    /// The residency lease which lends the exact sheets for a recording.
    pub source: Arc<dyn SpriteSheetSource>,
}

/// Identity of the publication and interface scale used to lay out a paint list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaintStamp {
    /// Store and manifest publication.
    pub head: thrum_asset::Head,
    /// Interface scale requested for this publication.
    pub scale: u32,
}

/// Immutable sprite rows in paint order, with positions in output pixels from the top left.
#[derive(Clone, Debug)]
pub struct PaintList {
    /// Output extent used to lay out these rows.
    pub extent: [u32; 2],
    /// Required cooked sheets; embedded-only lists have no stamp.
    pub stamp: Option<PaintStamp>,
    /// The first row is drawn first. A sprite's flash and additive effects are unused, and in
    /// an interface that keeps a glyph page its layer is the number of its clip, from one, or zero
    /// for none.
    pub rows: Arc<[SpriteRow]>,
    /// The parts of the picture that rows may be drawn inside, at most [`PaintList::CLIPS`].
    pub clips: Arc<[PaintClip]>,
    /// The glyph page its rows were laid out for, when the interface keeps one.
    pub glyphs: Option<Arc<GlyphSheet>>,
}

impl PaintList {
    /// Most clips one list may have.
    pub const CLIPS: usize = 64;

    /// Make a row of a cooked picture that fills a box keep the width of its edges, as a frame does
    /// whatever it is stretched round: `texels` from the left, the top, the right and the bottom,
    /// each of them `stretch` output pixels across.
    pub const fn keep_edges(row: &mut SpriteRow, texels: [f32; 4], stretch: f32) {
        row.flash = texels;
        row.additive = stretch;
    }
}

/// A part of the picture that rows are drawn inside.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PaintClip {
    /// Left and top edge, in output pixels.
    pub low: [i32; 2],
    /// Right and bottom edge, in output pixels.
    pub high: [i32; 2],
    /// Corner radius. Half the shorter side makes a disc.
    pub radius: f32,
    /// Over how many pixels inside its edge what it holds fades away. At none the edge is sharp.
    pub fade: f32,
}

/// One glyph's coverage and where it sits on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphTile {
    /// Top left corner on the page, in texels.
    pub origin: [u32; 2],
    /// Width and height in texels.
    pub size: [u32; 2],
    /// One coverage byte a texel, in rows from the top.
    pub coverage: Box<[u8]>,
}

/// The glyphs a paint list draws from. A row in the glyph slot names tile `frame - 1`, and
/// frame 0 is the [`Plate`]'s.
///
/// Tiles are only ever added within one epoch, so a stage uploads each once. A new epoch starts
/// the page afresh. The sheet holds every tile, so a stage prepared later catches up by itself.
#[derive(Clone, Debug, Default)]
pub struct GlyphSheet {
    /// Which start of the page these tiles belong to.
    pub epoch: u64,
    /// Every tile since the epoch began.
    pub tiles: Vec<Arc<GlyphTile>>,
}

impl GlyphSheet {
    /// Width and height of the page in texels.
    pub const PAGE: u32 = 2048;
    /// Most tiles one epoch may hold.
    pub const TILES: usize = 2048;
}

/// A filled, bordered rectangle with round corners, or the soft shadow of one, drawn from its
/// shape and so sharp at every size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Plate {
    /// Corner radius in output pixels. Half the shorter side makes a pill or a disc.
    pub radius: f32,
    /// Linear RGBA fill.
    pub fill: [f32; 4],
    /// Width of the border inside the edge, in output pixels.
    pub border: f32,
    /// Linear RGBA border, blended over the fill.
    pub edge: [f32; 4],
    /// How far the fill fades across the edge, in output pixels. A plate with blur has no border.
    pub blur: f32,
    /// How much of it a clock's hand has swept away from the top, from nothing at 0 to all at 1.
    pub swept: f32,
    /// How far it is turned about its middle, anticlockwise in radians.
    pub turned: f32,
}

/// Where the top left of a box is, in output pixels, once it is turned about its middle.
fn turned_about(origin: [f64; 2], size: [f64; 2], angle: f32) -> [f64; 2] {
    let (sin, cos) = f64::from(angle).sin_cos();
    let [x, y] = size.map(|side| side / 2.0);
    [
        cos.mul_add(-x, sin.mul_add(-y, origin[0] + x)),
        sin.mul_add(x, cos.mul_add(-y, origin[1] + y)),
    ]
}

impl Plate {
    /// The row that draws this plate over a box of output pixels, with the glyph page in `slot`.
    #[must_use]
    pub fn row(&self, slot: u32, origin: [f64; 2], size: [f32; 2]) -> SpriteRow {
        // A blurred edge reaches as far outside the box as inside it.
        let reach = self.blur.max(0.0);
        let origin = origin.map(|start| start - f64::from(reach));
        let size = size.map(|side| side + 2.0 * reach);
        let mut row = SpriteRow::new(0, turned_about(origin, size.map(f64::from), self.turned));
        row.sheet = slot;
        row.scale = size;
        row.rotation = self.turned;
        row.tint = self.fill;
        row.flash = self.edge;
        row.unlit = self.radius;
        row.sort = Some(f64::from(self.swept));
        // The two never meet, so one number carries both: a border inward or a blur outward.
        row.additive = if reach > 0.0 { -reach } else { self.border };
        row
    }
}

/// Work recorded by the interface stage for a frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct InterfaceFrameStats {
    /// Row and view bytes written to the queue, excluding preparation uploads.
    pub uploaded_bytes: usize,
    /// Rows dropped for invalid input or capacity.
    pub dropped_rows: u32,
    /// The paint list was laid out for a different extent.
    pub extent_mismatch: bool,
    /// Publication of the drawn list, if it used cooked sheets.
    pub stamp: Option<PaintStamp>,
    /// No list matched the publication lent to this frame.
    pub stamp_mismatch: bool,
    /// Time spent preparing the stage's uploads for the frame.
    pub upload_cpu: Duration,
    /// CPU time to encode the interface pass or append its draw.
    pub encode_cpu: Duration,
}

/// Descriptors retained by target preparation without retaining GPU state.
#[derive(Clone)]
pub(crate) struct SpriteInputs(Vec<(ResourceDescriptor, AccessKind, u64)>);

impl SpriteInputs {
    pub(super) fn new(sprites: &SpritePass) -> Self {
        let buffers = [
            (
                VIEW_BYTES,
                wgpu::BufferUsages::UNIFORM,
                AccessKind::UniformRead,
            ),
            (
                sprites.rows.size(),
                wgpu::BufferUsages::STORAGE,
                AccessKind::StorageRead,
            ),
            (
                sprites.order.size(),
                wgpu::BufferUsages::STORAGE,
                AccessKind::StorageRead,
            ),
            (
                sprites.frames.size(),
                wgpu::BufferUsages::STORAGE,
                AccessKind::StorageRead,
            ),
        ];
        let mut resources = Vec::with_capacity(buffers.len() + sprites.sheets.len());
        resources.extend(buffers.map(|(bytes, usage, kind)| {
            (ResourceDescriptor::Buffer { bytes, usage }, kind, bytes)
        }));
        resources.extend(sprites.sheets.iter().map(|(sheet, _)| {
            (
                ResourceDescriptor::of_texture(sheet),
                AccessKind::SampledRead,
                1,
            )
        }));
        Self(resources)
    }

    pub(crate) fn reads(&self, graph: &mut FrameGraph) -> Result<Vec<Access>, RenderError> {
        self.0
            .iter()
            .map(|(descriptor, kind, end)| {
                let id = graph.resource(
                    descriptor.clone(),
                    ResourceScope::Imported { initialized: true },
                )?;
                Ok(Access::new(id, 0..*end, *kind))
            })
            .collect()
    }
}

pub(crate) fn append_sdr(
    graph: &mut FrameGraph,
    keys: &mut BTreeSet<PipelineKey>,
    output: &ResourceId,
    reads: Vec<Access>,
    generation: u64,
    display: usize,
    required: bool,
) -> Result<usize, RenderError> {
    let key = PipelineRole::Interface.pipeline_key(generation, 0);
    keys.insert(key);
    let mut accesses = reads;
    accesses.push(Access::new(
        output.clone(),
        0..1,
        AccessKind::AttachmentLoad,
    ));
    let pass = graph.declare(
        PassKey::Interface,
        PassBody {
            scope: PassScope::View(1),
            pipeline: Some(key),
            accesses,
            external_side_effect: required,
        },
    );
    graph.dependency(display, pass)?;
    Ok(pass)
}

pub(crate) fn sdr_view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some(PASS),
        format: Some(SDR_VIEW),
        ..Default::default()
    })
}

pub(super) struct FloatStage {
    pub(super) pipeline: crate::runtime::RenderPipeline,
    pub(super) bindings: SpriteBindings,
    extent: Option<[u32; 2]>,
}

pub(crate) struct PreparedInterface {
    pub(super) scene: SpriteScene,
    cooked: Option<InterfaceSheets>,
    pub(super) sprites: SpritePass,
    pub(super) bindings: SpriteBindings,
    pub(super) float: Option<FloatStage>,
    pub(super) paint_list: Option<Arc<[SpriteRow]>>,
    /// The size of the last picture it painted over, and whether that was the float one.
    pub(super) drawn: Option<([u32; 2], bool)>,
    sdr_extent: Option<[u32; 2]>,
    dropped_rows: u32,
    encode_cpu: Cell<Duration>,
}

impl PreparedInterface {
    pub(crate) async fn prepare(
        capabilities: &DeviceCapabilities,
        queue: &wgpu::Queue,
        config: &InterfaceConfig,
    ) -> Result<Self, RenderError> {
        let mut scene = SpriteScene::empty(config.row_capacity);
        scene.sheets.clone_from(&config.sheets);
        scene.glyphs = config.glyphs;
        if let Some(cooked) = &config.cooked {
            for name in &cooked.names {
                scene.add_indexed_sheet(name)?;
            }
            scene.lease = Some(Arc::clone(&cooked.source));
        }
        let device = capabilities.site();
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let sprites = SpritePass::prepare(
            capabilities,
            queue,
            &scene,
            PipelineRole::Interface.pipeline_key(capabilities.generation(), 0),
            SDR_VIEW,
            PASS,
        );
        let result = sprites.map(|sprites| {
            sprites.initialize_paint_order(queue);
            let bindings = sprites.bind(device, None);
            let float = (cfg!(target_os = "macos")
                && capabilities.adapter().backend == wgpu::Backend::Metal)
                .then(|| {
                    let pipeline = SpritePass::pipeline(config.glyphs, device, SCENE_FORMAT, PASS);
                    let bindings = sprites.bind_for_pipeline(device, &pipeline);
                    FloatStage {
                        pipeline,
                        bindings,
                        extent: None,
                    }
                });
            Self {
                scene,
                cooked: config.cooked.clone(),
                sprites,
                bindings,
                float,
                paint_list: None,
                drawn: None,
                sdr_extent: None,
                dropped_rows: 0,
                encode_cpu: Cell::new(Duration::ZERO),
            }
        });
        if let Some(error) = scope.pop().await {
            return Err(RenderError::Gpu(error));
        }
        result
    }

    pub(crate) fn config(&self) -> InterfaceConfig {
        InterfaceConfig {
            sheets: self.scene.sheets.clone(),
            cooked: self.cooked.clone(),
            row_capacity: self.scene.row_capacity,
            glyphs: self.scene.glyphs,
        }
    }

    pub(crate) fn inputs(&self) -> SpriteInputs {
        SpriteInputs::new(&self.sprites)
    }

    pub(crate) fn encode_sdr(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        compiled: &CompiledPass,
        output: GraphColorAttachment<'_>,
        timings: Option<&mut GpuTimings>,
    ) -> Result<(), RenderError> {
        let start = Instant::now();
        let extent = [
            output.view.texture().width(),
            output.view.texture().height(),
        ];
        let mut pass = compiled
            .begin_render(
                encoder,
                [Some(output)],
                None,
                self.sprites.key.device_generation,
                timings,
            )?
            .ok_or(RenderError::GraphPassMismatch)?;
        self.draw(&mut pass, extent, false);
        drop(pass);
        self.record_encode(start);
        Ok(())
    }

    pub(crate) fn upload(
        &mut self,
        queue: &wgpu::Queue,
        capabilities: &DeviceCapabilities,
        paint: Option<&PaintList>,
        prepared: Option<&PaintList>,
        sdr_extent: Option<[u32; 2]>,
        float_extent: Option<[u32; 2]>,
    ) -> Result<InterfaceFrameStats, RenderError> {
        let start = Instant::now();
        self.encode_cpu.set(Duration::ZERO);
        let stamp = if self.cooked.is_some() {
            let stamp = self.sprites.sync_paint_sheets(capabilities, &self.scene)?;
            let device = capabilities.site();
            if self.sprites.bind_paint_sheets(
                device,
                &self.scene,
                &mut self.bindings,
                &self.sprites.pipeline,
            ) {
                self.paint_list = None;
            }
            if let Some(float) = &mut self.float {
                self.sprites.bind_paint_sheets(
                    device,
                    &self.scene,
                    &mut float.bindings,
                    &float.pipeline,
                );
            }
            stamp
        } else {
            None
        };
        let selected = prepared
            .into_iter()
            .chain(paint)
            .find(|list| self.scene.glyphs || list.stamp == stamp);
        let Some(paint) = selected else {
            self.paint_list = None;
            self.bindings.count = 0;
            self.dropped_rows = 0;
            return Ok(InterfaceFrameStats {
                stamp_mismatch: stamp.is_some(),
                upload_cpu: start.elapsed(),
                ..InterfaceFrameStats::default()
            });
        };
        let mut uploaded_bytes = paint
            .glyphs
            .as_deref()
            .map_or(0, |sheet| self.sprites.upload_glyphs(queue, sheet));
        uploaded_bytes += self.sprites.upload_clips(queue, &paint.clips);
        if self
            .paint_list
            .as_ref()
            .is_none_or(|previous| !Arc::ptr_eq(previous, &paint.rows))
        {
            let (bytes, dropped) =
                self.sprites
                    .upload_paint_rows(queue, &self.scene, &paint.rows, &mut self.bindings);
            uploaded_bytes += bytes;
            self.dropped_rows = dropped;
            self.paint_list = Some(Arc::clone(&paint.rows));
        }
        let float = float_extent.map(|extent| (extent, true));
        self.drawn = float.or(sdr_extent.map(|extent| (extent, false)));
        if self.bindings.count > 0 {
            uploaded_bytes += update_view(queue, &self.bindings, &mut self.sdr_extent, sdr_extent);
            if let Some(float) = &mut self.float {
                uploaded_bytes +=
                    update_view(queue, &float.bindings, &mut float.extent, float_extent);
            }
        }
        Ok(InterfaceFrameStats {
            uploaded_bytes,
            stamp,
            stamp_mismatch: false,
            dropped_rows: self.dropped_rows,
            extent_mismatch: Some(paint.extent) != float_extent.or(sdr_extent),
            upload_cpu: start.elapsed(),
            encode_cpu: Duration::ZERO,
        })
    }

    pub(crate) fn encode_cpu(&self) -> Duration {
        self.encode_cpu.get()
    }

    fn record_encode(&self, start: Instant) {
        self.encode_cpu.set(self.encode_cpu.get() + start.elapsed());
    }

    pub(crate) fn draw_float(&self, pass: &mut wgpu::RenderPass<'_>, extent: [u32; 2]) {
        if self.bindings.count != 0 {
            let start = Instant::now();
            self.draw(pass, extent, true);
            self.record_encode(start);
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, extent: [u32; 2], float: bool) {
        if self.bindings.count == 0 {
            return;
        }
        let (pipeline, group) = if float {
            let float = self
                .float
                .as_ref()
                .expect("prepared float interface target");
            (&float.pipeline, &float.bindings.group)
        } else {
            (&self.sprites.pipeline, &self.bindings.group)
        };
        let [width, height] = extent;
        pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
        pass.set_scissor_rect(0, 0, width, height);
        SpritePass::draw_rows(pass, pipeline, group, self.bindings.count);
    }
}

fn update_view(
    queue: &wgpu::Queue,
    bindings: &SpriteBindings,
    cached_extent: &mut Option<[u32; 2]>,
    extent: Option<[u32; 2]>,
) -> usize {
    let Some([width, height]) = extent.filter(|&extent| Some(extent) != *cached_extent) else {
        return 0;
    };
    let view = SpriteView {
        centre: [f64::from(width) / 2.0, -f64::from(height) / 2.0],
        pixels_per_unit: 1.0,
    };
    let scale = view
        .clip_scale([width, height])
        .expect("validated output extent");
    SpritePass::write_view(queue, bindings, view, scale, 1.0);
    *cached_extent = extent;
    usize::try_from(VIEW_BYTES).expect("small sprite view")
}
