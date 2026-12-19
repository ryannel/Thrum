//! A game-authored WGSL material hook for cooked meshes, replaced by explicit reloads.
//!
//! The hook is one WGSL function:
//!
//! ```wgsl
//! fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
//!     var out = surface;
//!     out.roughness = mix(surface.roughness, 0.95, smoothstep(0.6, 0.9, at.normal.y));
//!     return out;
//! }
//! ```
//!
//! `CookedSurface` holds the surface factors (base colour, roughness, metalness, emission) and
//! `CookedSurfacePoint` where the fragment is shaded (`uv`, `world`, `normal`). The scene's own
//! fragment shading reads the factors the hook returns, so lighting keeps one authority; nothing
//! else of the material record, the bindings or the cull and shadow pipelines changes. Without a
//! hook the cooked mesh pipeline compiles exactly the source it always has.
//!
//! A hook reads world time through `fn cooked_simulation_seconds() -> f32`: the submitted
//! world's committed source tick times its tick duration, rounded once to `f32`. It is zero at
//! tick zero and while the world is still, holds through a pause, jumps straight to the next
//! sampled tick after a skipped frame and to the chosen endpoint on a replay or rewind, and never
//! interpolates between ticks. Its fractional precision falls on long runs (values are about
//! 1 ms apart from 8192 s and 4 ms apart from 32768 s). With V increasing down a card, this marks
//! a band an eighth of the card tall from V = 0.25 × seconds, moving a quarter of the card down
//! each second (V ¼ to ⅜ at one second, ½ to ⅝ at two):
//!
//! ```wgsl
//! fn cooked_surface(surface: CookedSurface, at: CookedSurfacePoint) -> CookedSurface {
//!     var out = surface;
//!     if fract(at.uv.y - 0.25 * cooked_simulation_seconds()) < 0.125 {
//!         out.base_colour = vec4(1.0, 0.9, 0.2, 1.0);
//!         out.emissive = vec3(2.0, 1.8, 0.4);
//!     }
//!     return out;
//! }
//! ```
//!
//! In a `thrum_app` game the clock advances with the world's fixed step:
//! `SkyGame::with_tick_duration(Duration::from_millis(10))` then
//! `with_meshes_and_material(meshes, Some(("scroll.wgsl", SOURCE)))`. The default still world
//! stays at tick zero, so the band does not move, and `StillWorld::pause` holds the source tick.
//!
//! [`MaterialReload::request`] prepares a replacement mesh pipeline outside frame recording. Natively
//! one compile thread runs at a time per handle, and only the newest request waits behind it. In
//! the browser, which has no threads, the request creates the module and pipeline in the caller's
//! task through WebGPU's synchronous methods: wgpu 30.0.1 does not expose
//! `createRenderPipelineAsync`, so a cold compile stalls the page for hundreds of milliseconds.
//! The reload is a development tool and stays out of ordinary play. The candidate becomes eligible only once
//! its compilation messages and its validation error scope have both resolved. The next frame
//! boundary draws it, and the submission carrying that frame promotes it: it becomes the accepted
//! hook, the meshes restart motion history once, and resident products and bindings are kept.
//! A rejected candidate leaves the previous pipeline drawing, with diagnostics translated to the
//! hook's own file, line and column. A newer request supersedes an older one, and a candidate
//! prepared for a retired device or scene surface is dropped. A rebuilt device or surface draws
//! the built-in material until the last accepted hook has compiled and validated for it again
//! through the same single compile owner, then draws the hook; a hook that no longer validates is dropped
//! with its diagnostics.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;

mod error;
pub use error::MaterialReadError;
use thrum_render::contribution::{SceneSurface, material_hook_point};

/// The glue function that wraps the scene's material hook point.
const WRAPPER: &str = "cooked_hooked_material";

/// WGSL source of a game's material hook and the name its diagnostics use, such as its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialHook {
    /// Shown in diagnostics as the hook's file.
    pub name: String,
    /// WGSL defining `cooked_surface`; see the [module](self) documentation.
    pub source: String,
}

impl MaterialHook {
    /// Read a hook from a WGSL file, named by its path.
    ///
    /// # Errors
    /// The file cannot be read as UTF-8 text.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read(path: &std::path::Path) -> Result<Self, MaterialReadError> {
        std::fs::read_to_string(path)
            .map(|source| Self {
                name: path.display().to_string(),
                source,
            })
            .map_err(|source| MaterialReadError::Io {
                path: path.into(),
                source,
            })
    }
}

/// One compiler or validation message, located in the hook's own source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialDiagnostic {
    /// The hook's [`MaterialHook::name`].
    pub file: String,
    /// 1-based line in the hook, or 0 when the message points outside it (for example at the
    /// glue that calls a missing `cooked_surface`) or has no location.
    pub line: u32,
    /// 1-based column in characters, or 0 with `line`.
    pub column: u32,
    /// The compiler's message, without its rendering of the combined source.
    pub message: String,
}

impl fmt::Display for MaterialDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "{}: {}", self.file, self.message)
        } else {
            write!(
                f,
                "{}:{}:{}: {}",
                self.file, self.line, self.column, self.message
            )
        }
    }
}

/// Where the time of one reload went, measured from its request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ReloadTiming {
    /// Time spent inside [`MaterialReload::request`] on the caller's thread: queueing, and a
    /// thread spawn when no compile was running, natively; in the browser the synchronous
    /// WebGPU shader module and pipeline creation calls themselves.
    pub call: Duration,
    /// Creating the shader module and pipeline (on the compile thread natively).
    pub prepare: Duration,
    /// Until the compilation messages and validation scope were seen resolved at a frame boundary.
    pub eligible: Duration,
    /// Until it was installed: the first submitted frame that recorded draws of a resident cooked
    /// mesh with it. The GPU cull may still have drawn no primitive of that mesh; visibility is
    /// reported separately, by [`crate::CookedStats::visible_meshlets`].
    pub drawn: Duration,
}

/// What became of one request, read with [`MaterialReload::take_outcomes`]. Each request gets
/// exactly one of `Promoted`, `Rejected`, `Superseded` or `Retired`; `Dropped` answers no request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MaterialOutcome {
    /// The hook is installed: from the reported submission on, every cooked mesh draw records it.
    /// This says nothing about visible pixels (see [`ReloadTiming::drawn`]).
    Promoted {
        /// Request serial.
        serial: u64,
        /// The hook's name.
        name: String,
        /// Where the time went.
        timing: ReloadTiming,
    },
    /// The hook failed to compile or validate; the previous pipeline keeps drawing.
    Rejected {
        /// Request serial.
        serial: u64,
        /// Every error, located in the hook where possible.
        diagnostics: Vec<MaterialDiagnostic>,
    },
    /// A newer request arrived before this one could draw.
    Superseded {
        /// Request serial.
        serial: u64,
    },
    /// The device or scene surface it was prepared for was replaced before it could draw;
    /// the replacement draws the last accepted hook.
    Retired {
        /// Request serial.
        serial: u64,
    },
    /// The accepted hook could not be restored on a replaced device or surface (it no longer
    /// validates there, or its compile could not start), so the built-in material draws until
    /// a new request is promoted. Restores are not requests and use no serial.
    Dropped {
        /// The hook's name.
        name: String,
        /// Why it could not be restored, located in the hook where possible.
        diagnostics: Vec<MaterialDiagnostic>,
    },
}

impl MaterialOutcome {
    /// The request this outcome answers; `None` for [`Self::Dropped`], which answers none.
    #[must_use]
    pub fn serial(&self) -> Option<u64> {
        match self {
            Self::Promoted { serial, .. }
            | Self::Rejected { serial, .. }
            | Self::Superseded { serial }
            | Self::Retired { serial } => Some(*serial),
            Self::Dropped { .. } => None,
        }
    }
}

impl fmt::Display for MaterialOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Promoted {
                serial,
                name,
                timing,
            } => write!(
                f,
                "material {serial} ({name}) installed: call {:.2} ms, prepare {:.2} ms, eligible {:.2} ms, installed {:.2} ms",
                timing.call.as_secs_f64() * 1e3,
                timing.prepare.as_secs_f64() * 1e3,
                timing.eligible.as_secs_f64() * 1e3,
                timing.drawn.as_secs_f64() * 1e3,
            ),
            Self::Rejected {
                serial,
                diagnostics,
            } => {
                write!(
                    f,
                    "material {serial} refused; the previous material keeps drawing"
                )?;
                for diagnostic in diagnostics {
                    write!(f, "\n  {diagnostic}")?;
                }
                Ok(())
            }
            Self::Superseded { serial } => {
                write!(f, "material {serial} superseded by a newer reload")
            }
            Self::Retired { serial } => write!(
                f,
                "material {serial} was prepared for a replaced device; the last accepted material draws again once it validates there (reload again)"
            ),
            Self::Dropped { name, diagnostics } => {
                write!(
                    f,
                    "material {name} could not be restored on the replaced device; the built-in material draws until a reload succeeds"
                )?;
                for diagnostic in diagnostics {
                    write!(f, "\n  {diagnostic}")?;
                }
                Ok(())
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
type Pending<T> = Pin<Box<dyn Future<Output = T> + Send>>;
#[cfg(target_arch = "wasm32")]
type Pending<T> = Pin<Box<dyn Future<Output = T>>>;

/// What a replacement mesh pipeline compiles against: one prepared scene surface.
#[derive(Clone)]
pub(crate) struct Target {
    pub(crate) generation: u64,
    /// Counts surfaces the contribution has been rebuilt for.
    pub(crate) epoch: u64,
    pub(crate) device: thrum_render::runtime::DeviceSite,
    pub(crate) scene_source: Arc<str>,
    pub(crate) dry_source: Option<Arc<str>>,
    pub(crate) secondary_source: Option<Arc<str>>,
    pub(crate) main: MeshSurface,
    pub(crate) receiver: Option<MeshSurface>,
    pub(crate) secondary: Vec<MeshSurface>,
    pub(crate) stages: Option<crate::mesh_stages::Layout>,
    /// Scene group 2 extended with the cooked clock: every rigid mesh pipeline, hooked or not,
    /// binds its material through this one layout, so a promoted hook keeps the bound groups.
    pub(crate) rigid_material: thrum_render::runtime::PipelineInput<wgpu::BindGroupLayout>,
}

/// The binding of the cooked clock in the rigid material group, after the scene's six entries,
/// foliage's sample and mask (6, 7), the volume's (8 to 10) and foliage coverage (11).
pub(crate) const CLOCK_BINDING: u32 = 12;
/// One `vec4<f32>` uniform; x holds the committed simulation seconds.
pub(crate) const CLOCK_BYTES: u64 = 16;

/// Scene material entries plus the cooked clock, read only by hooked fragments.
pub(crate) fn rigid_material_entries() -> Vec<wgpu::BindGroupLayoutEntry> {
    let mut entries = Vec::from(thrum_render::binding::scene_material_entries());
    entries.push(thrum_render::binding::uniform(
        CLOCK_BINDING,
        wgpu::ShaderStages::FRAGMENT,
        CLOCK_BYTES,
    ));
    entries
}

#[derive(Clone)]
pub(crate) struct MeshSurface {
    pub(crate) layout: thrum_render::runtime::PipelineInput<wgpu::PipelineLayout>,
    pub(crate) fragment_entry: &'static str,
    pub(crate) color_formats: Vec<Option<wgpu::ColorTargetState>>,
    pub(crate) depth_format: wgpu::TextureFormat,
    pub(crate) receiver: bool,
}

impl MeshSurface {
    pub(crate) fn depth(&self) -> wgpu::DepthStencilState {
        wgpu::DepthStencilState {
            format: self.depth_format,
            depth_write_enabled: Some(!self.receiver),
            depth_compare: Some(if self.receiver {
                wgpu::CompareFunction::Equal
            } else {
                wgpu::CompareFunction::Greater
            }),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }
    }

    fn new(
        layout: thrum_render::runtime::PipelineInput<wgpu::PipelineLayout>,
        fragment_entry: &'static str,
        colors: &[wgpu::TextureFormat],
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        Self {
            layout,
            fragment_entry,
            color_formats: colors
                .iter()
                .map(|&format| {
                    Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })
                })
                .collect(),
            depth_format,
            receiver: false,
        }
    }
}

/// Pair each scene forward entry with the cooked entry of the same view and shadow kind.
fn fragment_entry(scene: &'static str, detail: bool) -> &'static str {
    if !detail {
        return scene;
    }
    match scene {
        "fragment" => "cooked_detail_fragment",
        "shadowed_fragment" => "cooked_detail_shadowed_fragment",
        "secondary_fragment" => "cooked_detail_secondary_fragment",
        "secondary_shadowed_fragment" => "cooked_detail_secondary_shadowed_fragment",
        _ => unreachable!("unknown scene forward entry {scene}"),
    }
}

fn cooked_scene(source: &str, detail: bool, secondary: bool) -> Arc<str> {
    if !detail {
        return source.into();
    }
    let entries = if secondary {
        include_str!("material/detail_secondary.wgsl")
    } else {
        include_str!("material/detail_forward.wgsl")
    };
    let normal = include_str!("material/detail_normal.wgsl");
    format!("{source}\n{normal}\n{entries}").into()
}

impl Target {
    pub(crate) fn new(surface: &SceneSurface<'_>, epoch: u64, detail: bool) -> Self {
        let rigid_material =
            surface
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("cooked rigid material"),
                    entries: &rigid_material_entries(),
                });
        // The cooked entries read no scene instance group, so the rigid layout stops at group 2.
        let main_layout = surface
            .device
            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("cooked mesh"),
                bind_group_layouts: &[
                    Some(surface.view_layout),
                    Some(surface.light_layout),
                    Some(&rigid_material),
                ],
                immediate_size: 0,
            });
        Self {
            generation: surface.generation,
            epoch,
            device: surface.device.clone(),
            scene_source: cooked_scene(surface.shader_source, detail, false),
            dry_source: surface
                .dry_shader_source
                .map(|source| cooked_scene(source, detail, false)),
            stages: None,
            secondary_source: surface
                .secondary_surfaces
                .first()
                .map(|view| cooked_scene(view.shader_source, detail, true)),
            main: MeshSurface::new(
                main_layout.clone(),
                fragment_entry(surface.fragment_entry, detail),
                &surface.color_formats,
                surface.depth_format,
            ),
            receiver: surface.ambient_receiver.map(|receiver| {
                let mut target = MeshSurface::new(
                    main_layout.clone(),
                    receiver.fragment_entry,
                    &[receiver.color_format],
                    receiver.depth_format,
                );
                target.receiver = true;
                target
            }),
            secondary: surface
                .secondary_surfaces
                .iter()
                .map(|view| {
                    let layout =
                        surface
                            .device
                            .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                                label: Some("cooked secondary mesh"),
                                bind_group_layouts: &[
                                    Some(view.view_layout),
                                    Some(view.light_layout),
                                    Some(&rigid_material),
                                ],
                                immediate_size: 0,
                            });
                    MeshSurface::new(
                        layout,
                        fragment_entry(view.fragment_entry, detail),
                        &[view.colour_format],
                        view.depth_format,
                    )
                })
                .collect(),
            rigid_material,
        }
    }

    fn identity(&self) -> (u64, u64) {
        (self.generation, self.epoch)
    }
}

/// The main mesh pipeline and the matching pipeline for every prepared secondary surface.
#[derive(Clone)]
pub(crate) struct MeshPipelines {
    pub(crate) main: wgpu::RenderPipeline,
    pub(crate) dry: Option<DryMesh>,
    pub(crate) receiver: Option<wgpu::RenderPipeline>,
    pub(crate) receiver_stages: Option<wgpu::RenderPipeline>,
    pub(crate) secondary: Vec<wgpu::RenderPipeline>,
    pub(crate) stages: Option<wgpu::RenderPipeline>,
}

#[derive(Clone)]
pub(crate) struct DryMesh {
    pub(crate) main: wgpu::RenderPipeline,
    pub(crate) stages: Option<wgpu::RenderPipeline>,
}

impl Target {
    pub(crate) fn meshes(
        &self,
        main: &wgpu::ShaderModule,
        secondary_source: Option<&str>,
    ) -> MeshPipelines {
        let secondary = secondary_source.map_or_else(Default::default, |source| {
            let module = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("cooked secondary mesh"),
                    source: wgpu::ShaderSource::Wgsl(source.into()),
                });
            self.secondary
                .iter()
                .map(|view| mesh_pipeline(&self.device, view, &module))
                .collect()
        });
        MeshPipelines {
            main: mesh_pipeline(&self.device, &self.main, main),
            dry: None,
            receiver: self
                .receiver
                .as_ref()
                .map(|target| mesh_pipeline(&self.device, target, main)),
            receiver_stages: None,
            secondary,
            stages: None,
        }
    }

    pub(crate) fn dry_mesh(&self, source: &str) -> DryMesh {
        let module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("cooked dry material"),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            });
        DryMesh {
            main: mesh_pipeline(&self.device, &self.main, &module),
            stages: self
                .stages
                .as_ref()
                .map(|stages| stages.compile(&self.device, &self.main, source, "cooked_mesh")),
        }
    }
}

pub(crate) fn cooked_primitive() -> wgpu::PrimitiveState {
    wgpu::PrimitiveState {
        cull_mode: Some(wgpu::Face::Back),
        ..Default::default()
    }
}

/// The hooked shader source and where the hook starts in it.
struct Combined {
    text: String,
    hook_offset: usize,
}

/// The scene source with its material hook point wrapped by the glue, followed by the cooked
/// entries, the glue and the hook.
fn combine(
    scene_source: &str,
    hook: &str,
) -> Result<Combined, thrum_render::contribution::HookPointError> {
    let point = material_hook_point(scene_source)?;
    let mut text = format!(
        "{}{WRAPPER}({}, input){}",
        &scene_source[..point.start],
        &scene_source[point.clone()],
        &scene_source[point.end..]
    );
    text.push('\n');
    text.push_str(&crate::draw::cooked_vertex_source(scene_source));
    text.push('\n');
    text.push_str(include_str!("material.wgsl"));
    let hook_offset = text.len();
    text.push_str(hook);
    Ok(Combined { text, hook_offset })
}

/// The mesh pipeline of `target` with `module`'s entries: the one descriptor every cooked mesh
/// pipeline uses, hooked or not.
pub(crate) fn mesh_pipeline(
    device: &thrum_render::runtime::DeviceSite,
    target: &MeshSurface,
    module: &wgpu::ShaderModule,
) -> wgpu::RenderPipeline {
    let model_attributes = wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Uint32];
    device.render(&wgpu::RenderPipelineDescriptor {
        label: Some("cooked mesh"),
        layout: Some(&target.layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("cooked_vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![1 => Snorm16x2, 2 => Float32x2],
                }),
                Some(wgpu::VertexBufferLayout {
                    array_stride: crate::draw::INSTANCE_BYTES,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &model_attributes,
                }),
            ],
        },
        primitive: cooked_primitive(),
        depth_stencil: Some(target.depth()),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(target.fragment_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &target.color_formats,
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// A compile result that may still be pending.
enum Resolving<T> {
    Pending(Pending<T>),
    Ready(T),
}

impl<T> Resolving<T> {
    /// Poll once, without a runtime: native results are ready on creation, and a browser
    /// promise stores its value when it settles, so a later poll finds it.
    fn poll_now(&mut self) -> bool {
        let Self::Pending(future) = self else {
            return true;
        };
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(value) => {
                *self = Self::Ready(value);
                true
            }
            Poll::Pending => false,
        }
    }

    fn ready(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            Self::Pending(_) => None,
        }
    }
}

/// A replacement pipeline whose compilation messages and validation scope may still be pending.
struct Candidate {
    serial: u64,
    target: (u64, u64),
    hook: MaterialHook,
    /// Byte offset of the hook in the combined source.
    hook_offset: usize,
    pipeline: Option<MeshPipelines>,
    requested: Instant,
    prepare: Duration,
    scope: Resolving<Option<wgpu::Error>>,
    info: Resolving<wgpu::CompilationInfo>,
    /// Errors found before compiling, such as an unsupported scene shader.
    refused: Vec<MaterialDiagnostic>,
    /// The accepted hook compiled again for a rebuilt surface, rather than a request.
    restore: bool,
}

impl Candidate {
    /// Create the module and pipeline for `hook` under a validation scope. The compilation
    /// messages and the scope resolve later and are polled at frame boundaries.
    fn prepare(target: &Target, hook: MaterialHook, serial: u64, requested: Instant) -> Self {
        let start = Instant::now();
        let mut candidate = Self {
            serial,
            target: target.identity(),
            hook,
            hook_offset: 0,
            pipeline: None,
            requested,
            prepare: Duration::ZERO,
            scope: Resolving::Ready(None),
            info: Resolving::Ready(wgpu::CompilationInfo {
                messages: Vec::new(),
            }),
            refused: Vec::new(),
            restore: false,
        };
        let sources = combine(&target.scene_source, &candidate.hook.source).and_then(|main| {
            let secondary = target
                .secondary_source
                .as_ref()
                .map(|source| combine(source, &candidate.hook.source))
                .transpose()?;
            let dry = target
                .dry_source
                .as_ref()
                .map(|source| combine(source, &candidate.hook.source))
                .transpose()?;
            Ok((main, secondary, dry))
        });
        match sources {
            Ok((combined, secondary, dry)) => {
                let scope = target
                    .device
                    .push_error_scope(wgpu::ErrorFilter::Validation);
                let module = target
                    .device
                    .create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some("cooked material hook"),
                        source: wgpu::ShaderSource::Wgsl(combined.text.as_str().into()),
                    });
                let mut pipelines = target.meshes(
                    &module,
                    secondary.as_ref().map(|source| source.text.as_str()),
                );
                pipelines.dry = dry.as_ref().map(|source| target.dry_mesh(&source.text));
                if let Some(stages) = &target.stages {
                    pipelines.stages = Some(stages.compile(
                        &target.device,
                        &target.main,
                        &combined.text,
                        "cooked_mesh",
                    ));
                    pipelines.receiver_stages = target.receiver.as_ref().map(|receiver| {
                        stages.compile(&target.device, receiver, &combined.text, "cooked_mesh")
                    });
                }
                candidate.pipeline = Some(pipelines);
                candidate.info = Resolving::Pending(Box::pin(module.get_compilation_info()));
                candidate.scope = Resolving::Pending(Box::pin(scope.pop()));
                candidate.hook_offset = combined.hook_offset;
            }
            Err(message) => candidate.refused.push(MaterialDiagnostic {
                file: candidate.hook.name.clone(),
                line: 0,
                column: 0,
                message: format!(
                    "{message}; the cooked material hook does not support this scene shader"
                ),
            }),
        }
        candidate.prepare = start.elapsed();
        candidate
    }

    /// The validated candidate, ready to draw.
    fn eligible(self, pipeline: MeshPipelines, restore: bool) -> Eligible {
        Eligible {
            serial: self.serial,
            pipeline,
            validated: self.requested.elapsed(),
            hook: self.hook,
            requested: self.requested,
            prepare: self.prepare,
            restore,
        }
    }

    /// Whether the compilation messages and the validation scope have both resolved.
    fn resolved(&mut self) -> bool {
        let info = self.info.poll_now();
        let scope = self.scope.poll_now();
        info && scope
    }

    /// Every error, translated to the hook; empty when the candidate is valid. Call once
    /// [`Self::resolved`].
    fn errors(&self) -> Vec<MaterialDiagnostic> {
        let mut errors = self.refused.clone();
        if let Some(info) = self.info.ready() {
            errors.extend(
                info.messages
                    .iter()
                    .filter(|message| message.message_type == wgpu::CompilationMessageType::Error)
                    .map(|message| self.translate(message)),
            );
        }
        if errors.is_empty()
            && let Some(Some(error)) = self.scope.ready()
        {
            // A pipeline error (for example a binding the layout lacks) has no source location.
            errors.push(MaterialDiagnostic {
                file: self.hook.name.clone(),
                line: 0,
                column: 0,
                message: summary(&error.to_string()),
            });
        }
        errors
    }

    fn translate(&self, message: &wgpu::CompilationMessage) -> MaterialDiagnostic {
        let text = summary(&message.message);
        let located = message.location.and_then(|location| {
            let offset = usize::try_from(location.offset).ok()?;
            locate(&self.hook.source, offset.checked_sub(self.hook_offset)?)
        });
        let (line, column, message) = match located {
            Some((line, column)) => (line, column, text),
            None if message.location.is_some() => (
                0,
                0,
                format!("{text} (in the engine's code around the hook)"),
            ),
            None => (0, 0, text),
        };
        MaterialDiagnostic {
            file: self.hook.name.clone(),
            line,
            column,
            message,
        }
    }
}

/// 1-based line and character column of a byte offset in `source`.
fn locate(source: &str, offset: usize) -> Option<(u32, u32)> {
    let before = source.get(..offset)?;
    let line_start = before.rfind('\n').map_or(0, |at| at + 1);
    let line = before.matches('\n').count() + 1;
    let column = before[line_start..].chars().count() + 1;
    Some((u32::try_from(line).ok()?, u32::try_from(column).ok()?))
}

/// A compiler message without naga's rendering of the combined source: its first line, without
/// the shader label, plus any `= note` lines.
fn summary(message: &str) -> String {
    let mut lines = message
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or("shader error");
    let first = first
        .strip_prefix("Shader validation ")
        .or_else(|| {
            first
                .strip_prefix("Shader '")
                .and_then(|rest| rest.split_once("' parsing "))
                .map(|(_, rest)| rest)
        })
        .unwrap_or(first);
    let first = first.strip_prefix("error: ").unwrap_or(first);
    let mut text = first.to_owned();
    for note in lines.filter_map(|line| line.strip_prefix("= ")) {
        text.push_str("; ");
        text.push_str(note);
    }
    text
}

/// A validated candidate waiting for the frame boundary that draws it.
pub(crate) struct Eligible {
    pub(crate) serial: u64,
    pub(crate) pipeline: MeshPipelines,
    hook: MaterialHook,
    requested: Instant,
    prepare: Duration,
    validated: Duration,
    /// The accepted hook restored on a rebuilt surface, rather than a request.
    restore: bool,
}

/// One compile: a request, or the accepted hook restored for a rebuilt surface.
struct Job {
    hook: MaterialHook,
    serial: u64,
    requested: Instant,
    restore: bool,
}

/// At most one compile at a time. Behind it wait only the newest request and the accepted hook's
/// restore for the current surface, which compiles first.
struct Queue<J> {
    running: bool,
    waiting: Option<J>,
    restore: Option<J>,
}

impl<J> Default for Queue<J> {
    fn default() -> Self {
        Self {
            running: false,
            waiting: None,
            restore: None,
        }
    }
}

impl<J> Queue<J> {
    /// Make `job` the waiting one; returns the waiting job it replaces, which never compiles.
    fn push(&mut self, job: J) -> Option<J> {
        self.waiting.replace(job)
    }

    /// The waiting restore, else the waiting request, to compile now, unless a compile is running.
    fn start(&mut self) -> Option<J> {
        if self.running {
            return None;
        }
        let job = self.restore.take().or_else(|| self.waiting.take())?;
        self.running = true;
        Some(job)
    }

    /// The running compile ended.
    fn finished(&mut self) {
        self.running = false;
    }
}

/// The accepted hook and every request's progress, shared by the contribution and its handles.
#[derive(Default)]
struct State {
    target: Option<Target>,
    /// Identity of the current scene surface; candidates for any other cannot publish.
    surface: Option<(u64, u64)>,
    /// Newest request serial.
    latest: u64,
    /// Caller time of the newest request.
    latest_call: Duration,
    queue: Queue<Job>,
    candidate: Option<Candidate>,
    /// The accepted hook prepared for a rebuilt surface, drawn once it validates there.
    restoring: Option<Candidate>,
    /// The accepted hook and the serial of the request that brought it.
    accepted: Option<(MaterialHook, u64)>,
    /// Whether the mesh pipeline draws the accepted hook; false while it is being restored.
    drawing: bool,
    outcomes: Vec<MaterialOutcome>,
    /// Counts changes a report shows: outcomes, whether the accepted hook draws, and readiness.
    revision: u64,
    /// A validated request held until a submitted frame records a resident cooked mesh with it.
    ready: Option<u64>,
}

impl State {
    fn report(&mut self, outcome: MaterialOutcome) {
        if outcome.serial().is_some() && outcome.serial() == self.ready {
            self.ready = None;
        }
        self.outcomes.push(outcome);
        self.revision += 1;
    }

    /// The waiting request and the surface to compile it for, if no compile is running.
    fn start(&mut self) -> Option<(Target, Job)> {
        let target = self.target.clone()?;
        self.queue.start().map(|job| (target, job))
    }

    /// Keep the newest candidate for the current surface; anything else cannot publish. A
    /// restore is kept while its surface is current and its hook is still the accepted one.
    fn post(&mut self, candidate: Candidate) {
        if candidate.restore {
            if self.surface == Some(candidate.target)
                && self.accepted.as_ref().map(|(_, serial)| *serial) == Some(candidate.serial)
            {
                self.restoring = Some(candidate);
            }
        } else if candidate.serial != self.latest {
            self.report(MaterialOutcome::Superseded {
                serial: candidate.serial,
            });
        } else if self.surface != Some(candidate.target) {
            self.report(MaterialOutcome::Retired {
                serial: candidate.serial,
            });
        } else if let Some(older) = self.candidate.replace(candidate) {
            self.report(MaterialOutcome::Superseded {
                serial: older.serial,
            });
        }
    }

    /// The scene surface is now `surface`: candidates and a restore for the old one cannot
    /// publish, and the accepted hook stops drawing until it is restored.
    fn rebuilt(&mut self, surface: (u64, u64)) {
        if let Some(candidate) = self.candidate.take() {
            self.report(MaterialOutcome::Retired {
                serial: candidate.serial,
            });
        }
        self.restoring = None;
        self.queue.restore = None;
        self.surface = Some(surface);
        if self.accepted.is_some() && self.drawing {
            self.drawing = false;
            self.revision += 1;
        }
    }

    /// The scene surface is now `surface`: as [`Self::rebuilt`], and the accepted hook is queued
    /// to compile for it through the one compile owner, ahead of any waiting request.
    fn retargeted(&mut self, surface: (u64, u64)) {
        self.rebuilt(surface);
        if let Some((hook, serial)) = self.accepted.clone() {
            self.queue.restore = Some(Job {
                hook,
                serial,
                requested: Instant::now(),
                restore: true,
            });
        }
    }

    /// The compile thread for `failed` could not start: nothing would start the jobs queued
    /// behind it either, so each is settled now. Requests are rejected; a restore drops the
    /// accepted hook, and the built-in material keeps drawing.
    #[cfg(not(target_arch = "wasm32"))]
    fn spawn_failed(&mut self, failed: (String, u64, bool), error: &str) {
        self.queue.finished();
        let queued: Vec<_> = [self.queue.restore.take(), self.queue.waiting.take()]
            .into_iter()
            .flatten()
            .map(|job| (job.hook.name, job.serial, job.restore))
            .collect();
        for (file, serial, restore) in std::iter::once(failed).chain(queued) {
            let diagnostics = vec![MaterialDiagnostic {
                file: file.clone(),
                line: 0,
                column: 0,
                message: format!("material compile thread failed to start: {error}"),
            }];
            if !restore {
                self.report(MaterialOutcome::Rejected {
                    serial,
                    diagnostics,
                });
            } else if self.accepted.as_ref().map(|(_, accepted)| *accepted) == Some(serial) {
                self.accepted = None;
                self.drawing = false;
                self.report(MaterialOutcome::Dropped {
                    name: file,
                    diagnostics,
                });
            }
        }
    }

    /// At a frame boundary on `surface`: consider the newest request's candidate.
    fn consider_candidate(&mut self, held: &mut Option<Eligible>, surface: (u64, u64)) {
        let Some(mut candidate) = self.candidate.take() else {
            return;
        };
        if candidate.serial != self.latest {
            self.report(MaterialOutcome::Superseded {
                serial: candidate.serial,
            });
            return;
        }
        if candidate.target != surface {
            self.report(MaterialOutcome::Retired {
                serial: candidate.serial,
            });
            return;
        }
        if !candidate.resolved() {
            self.candidate = Some(candidate);
            return;
        }
        let errors = candidate.errors();
        match candidate.pipeline.take() {
            Some(pipeline) if errors.is_empty() => {
                if let Some(previous) = held.replace(candidate.eligible(pipeline, false)) {
                    self.report(MaterialOutcome::Superseded {
                        serial: previous.serial,
                    });
                }
            }
            _ => self.report(MaterialOutcome::Rejected {
                serial: candidate.serial,
                diagnostics: errors,
            }),
        }
    }

    /// At a frame boundary on `surface` with nothing newer to draw: hold the accepted hook for
    /// a rebuilt surface once it has validated there, or drop it if it no longer does.
    fn consider_restore(&mut self, held: &mut Option<Eligible>, surface: (u64, u64)) {
        let Some(mut restoring) = self.restoring.take() else {
            return;
        };
        if restoring.target != surface {
            return;
        }
        if !restoring.resolved() {
            self.restoring = Some(restoring);
            return;
        }
        let errors = restoring.errors();
        match restoring.pipeline.take() {
            Some(pipeline) if errors.is_empty() => {
                *held = Some(restoring.eligible(pipeline, true));
            }
            _ => {
                // The built-in material keeps drawing.
                let name = self
                    .accepted
                    .take()
                    .map_or_else(String::new, |(hook, _)| hook.name);
                self.drawing = false;
                self.report(MaterialOutcome::Dropped {
                    name,
                    diagnostics: errors,
                });
            }
        }
    }
}

/// Explicit material reloads of one [`crate::CookedAssets`]; clones share it.
#[derive(Clone)]
pub struct MaterialReload(Arc<Mutex<State>>);

impl fmt::Debug for MaterialReload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MaterialReload")
            .field("accepted", &self.accepted())
            .finish_non_exhaustive()
    }
}

impl MaterialReload {
    pub(crate) fn new() -> Self {
        Self(Arc::new(Mutex::new(State::default())))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        // The state stays consistent between statements, so a panicked holder leaves it usable.
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Prepare `hook` to replace the cooked meshes' material, superseding any earlier request,
    /// and return its serial; its [`MaterialOutcome`] arrives through [`Self::take_outcomes`].
    /// Call it outside frame recording, for example from a key or button handler.
    ///
    /// One compile runs at a time. A request made while one runs waits, and a newer request
    /// supersedes it before it compiles. A request made before the assets have drawn their
    /// first frame is prepared when they first build their pipelines; its timing then includes
    /// that wait. Natively the compile runs on a thread and this call only queues it. In the
    /// browser this call creates the shader module and pipeline through WebGPU's synchronous
    /// methods (wgpu 30 has no asynchronous pipeline creation), so a cold compile can stall
    /// the page for hundreds of milliseconds: use it as a development tool, not in play.
    pub fn request(&self, hook: MaterialHook) -> u64 {
        let requested = Instant::now();
        let (serial, start) = {
            let mut state = self.state();
            state.latest += 1;
            let serial = state.latest;
            if let Some(earlier) = state.queue.push(Job {
                hook,
                serial,
                requested,
                restore: false,
            }) {
                state.report(MaterialOutcome::Superseded {
                    serial: earlier.serial,
                });
            }
            (serial, state.start())
        };
        if let Some((target, job)) = start {
            self.compile(target, job);
        }
        let call = requested.elapsed();
        let mut state = self.state();
        if state.latest == serial {
            state.latest_call = call;
        }
        serial
    }

    /// Compile `job`, then each job that waited meanwhile, until none waits.
    fn compile_queue(&self, mut target: Target, mut job: Job) {
        loop {
            // Compiles run during play, on this thread: declare them, so the
            // creation guard charges them to a transition rather than play.
            let region = target.device.transition(if job.restore {
                "material-restore"
            } else {
                "material-reload"
            });
            let mut candidate = Candidate::prepare(&target, job.hook, job.serial, job.requested);
            drop(region);
            candidate.restore = job.restore;
            let mut state = self.state();
            state.post(candidate);
            state.queue.finished();
            let Some(next) = state.start() else {
                return;
            };
            (target, job) = next;
        }
    }

    /// Native: compile on one thread per burst of jobs, which posts each candidate.
    #[cfg(not(target_arch = "wasm32"))]
    fn compile(&self, target: Target, job: Job) {
        let shared = self.clone();
        let failed = (job.hook.name.clone(), job.serial, job.restore);
        let spawned = std::thread::Builder::new()
            .name("thrum-cooked-material".into())
            .spawn(move || shared.compile_queue(target, job));
        if let Err(error) = spawned {
            self.state().spawn_failed(failed, &error.to_string());
        }
    }

    /// Browser: create the module and pipeline in the caller's task; results resolve later.
    #[cfg(target_arch = "wasm32")]
    fn compile(&self, target: Target, job: Job) {
        self.compile_queue(target, job);
    }

    /// Outcomes since the last call, oldest first.
    pub fn take_outcomes(&self) -> Vec<MaterialOutcome> {
        std::mem::take(&mut self.state().outcomes)
    }

    /// Name of the accepted hook, or `None` for the built-in material. After a device or scene
    /// surface is replaced the accepted hook stays accepted while it is restored; see
    /// [`Self::restoring`].
    #[must_use]
    pub fn accepted(&self) -> Option<String> {
        self.state()
            .accepted
            .as_ref()
            .map(|(hook, _)| hook.name.clone())
    }

    /// Whether the accepted hook is being compiled and validated again for a replaced device or
    /// scene surface, while the built-in material draws.
    #[must_use]
    pub fn restoring(&self) -> bool {
        let state = self.state();
        state.accepted.is_some() && !state.drawing
    }

    /// Serial of a request that compiled and validated and is held for drawing, but has no
    /// outcome yet: no submitted frame that recorded draws of a resident cooked mesh with it. That waits for
    /// resident cooked content, or for the next frame to be submitted (a skipped frame does not
    /// count). The first such submitted frame promotes it, unless a newer request or a rebuilt
    /// surface replaces it first.
    #[must_use]
    pub fn ready(&self) -> Option<u64> {
        self.state().ready
    }

    /// Counts changes to what [`Self::take_outcomes`], [`Self::restoring`] and [`Self::ready`]
    /// report, so an idle caller can skip building a report.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.state().revision
    }

    /// The scene surface changed to `target`, whose built-in pipelines already exist.
    /// Candidates for the old one cannot publish. The accepted hook and then any waiting request
    /// compile for this one through the same single compile owner, after a compile still running
    /// for the old surface. The built-in material draws until the accepted hook has validated.
    pub(crate) fn retarget(&self, target: &Target) {
        let start = {
            let mut state = self.state();
            state.retargeted(target.identity());
            state.target = Some(target.clone());
            state.start()
        };
        if let Some((target, job)) = start {
            self.compile(target, job);
        }
    }

    /// A held replacement can no longer draw (its surface was rebuilt).
    pub(crate) fn release(&self, held: &Eligible) {
        if !held.restore {
            self.state().report(MaterialOutcome::Retired {
                serial: held.serial,
            });
        }
    }

    /// At a frame boundary on the surface `target`: drop a held request that a newer one
    /// superseded, hold the newest candidate once it has resolved valid, and otherwise hold the
    /// accepted hook for a rebuilt surface once it has validated there.
    pub(crate) fn frame_boundary(&self, held: &mut Option<Eligible>, target: (u64, u64)) {
        let mut state = self.state();
        if held
            .as_ref()
            .is_some_and(|eligible| !eligible.restore && eligible.serial != state.latest)
            && let Some(eligible) = held.take()
        {
            state.report(MaterialOutcome::Superseded {
                serial: eligible.serial,
            });
        }
        // A held restore draws first; a newer request is considered once it is promoted.
        if held.as_ref().is_some_and(|eligible| eligible.restore) {
            return;
        }
        state.consider_candidate(held, target);
        if let Some(eligible) = held.as_ref()
            && !eligible.restore
            && state.ready != Some(eligible.serial)
        {
            state.ready = Some(eligible.serial);
            state.revision += 1;
        }
        if held.is_none() {
            state.consider_restore(held, target);
        }
    }

    /// The submission carrying the first frame that recorded a resident cooked mesh with `eligible`
    /// completed recording.
    pub(crate) fn promote(&self, eligible: Eligible) {
        let mut state = self.state();
        state.drawing = true;
        if eligible.restore {
            state.revision += 1;
            return;
        }
        let timing = ReloadTiming {
            call: state.latest_call,
            prepare: eligible.prepare,
            eligible: eligible.validated,
            drawn: eligible.requested.elapsed(),
        };
        state.report(MaterialOutcome::Promoted {
            serial: eligible.serial,
            name: eligible.hook.name.clone(),
            timing,
        });
        state.accepted = Some((eligible.hook, eligible.serial));
        // A restore of the previous hook is no longer wanted.
        state.restoring = None;
        state.queue.restore = None;
    }
}

#[cfg(test)]
mod clock_tests;
#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use super::{
        Candidate, Job, MaterialDiagnostic, MaterialHook, MaterialOutcome, MaterialReload, Queue,
        Resolving, State, combine, locate, summary,
    };

    /// The scene's material read, as the renderer's hook point matches it.
    const POINT: &str = "materials[input.material]";

    fn hook() -> MaterialHook {
        MaterialHook {
            name: "hooks/moss.wgsl".into(),
            source: String::new(),
        }
    }

    /// A candidate without a device: still compiling, or resolved and refused.
    fn candidate(serial: u64, target: (u64, u64), resolved: bool) -> Candidate {
        Candidate {
            serial,
            target,
            hook: hook(),
            hook_offset: 0,
            pipeline: None,
            requested: Instant::now(),
            prepare: Duration::ZERO,
            scope: if resolved {
                Resolving::Ready(None)
            } else {
                Resolving::Pending(Box::pin(std::future::pending()))
            },
            info: Resolving::Ready(wgpu::CompilationInfo {
                messages: Vec::new(),
            }),
            refused: vec![MaterialDiagnostic {
                file: "hooks/moss.wgsl".into(),
                line: 0,
                column: 0,
                message: "no longer compiles".into(),
            }],
            restore: false,
        }
    }

    fn reload(state: State) -> MaterialReload {
        MaterialReload(Arc::new(Mutex::new(state)))
    }

    #[test]
    fn one_compile_runs_and_only_the_newest_request_waits() {
        let mut queue = Queue::default();
        assert_eq!(queue.push(1), None);
        assert_eq!(queue.start(), Some(1));
        assert_eq!(queue.push(2), None);
        assert_eq!(queue.start(), None, "one compile at a time");
        assert_eq!(queue.push(3), Some(2), "2 never compiles");
        assert_eq!(queue.push(4), Some(3));
        queue.finished();
        assert_eq!(queue.start(), Some(4));
        queue.finished();
        assert_eq!(queue.start(), None);
    }

    #[test]
    fn requests_before_the_first_frame_coalesce_without_a_compile_target() {
        let material = MaterialReload::new();
        let first = material.request(hook());
        let mut newest_hook = hook();
        newest_hook.name = "hooks/newest.wgsl".into();
        let newest = material.request(newest_hook);

        assert_eq!(
            material.take_outcomes(),
            [MaterialOutcome::Superseded { serial: first }]
        );
        assert!(material.accepted().is_none());
        let mut state = material.state();
        let waiting = state.queue.waiting.as_ref().expect("waiting request");
        assert_eq!(waiting.serial, newest);
        assert_eq!(waiting.hook.name, "hooks/newest.wgsl");
        assert!(state.start().is_none(), "compilation waits for the scene");
        assert!(!state.queue.running);
    }

    #[test]
    fn a_burst_during_a_compile_supersedes_waiting_requests_before_they_compile() {
        let mut state = State::default();
        state.queue.running = true;
        let material = reload(state);
        let serials: Vec<u64> = (0..4).map(|_| material.request(hook())).collect();
        assert_eq!(serials, [1, 2, 3, 4]);
        assert_eq!(
            material.take_outcomes(),
            [1, 2, 3].map(|serial| MaterialOutcome::Superseded { serial })
        );
        let state = material.state();
        assert_eq!(state.queue.waiting.as_ref().map(|job| job.serial), Some(4));
        assert!(state.queue.running, "no second compile started");
    }

    #[test]
    fn a_replaced_device_draws_the_last_accepted_hook_after_the_restore_waits_for_the_old_compile()
    {
        // Serial 3 is accepted and drawing; serial 4 is compiling for the old device.
        let material = reload(State {
            surface: Some((1, 1)),
            latest: 4,
            accepted: Some((hook(), 3)),
            drawing: true,
            queue: Queue {
                running: true,
                ..Queue::default()
            },
            ..State::default()
        });
        material.state().retargeted((2, 1));
        {
            let mut state = material.state();
            assert!(state.queue.start().is_none(), "no second compile starts");
            assert_eq!(state.queue.restore.as_ref().map(|job| job.serial), Some(3));
        }
        // The new device draws the built-in material meanwhile.
        let mut held = None;
        material.frame_boundary(&mut held, (2, 1));
        assert!(held.is_none());
        assert!(material.restoring());
        // The old job completes: it cannot publish, and the restore compiles next.
        let restore = {
            let mut state = material.state();
            state.post(candidate(4, (1, 1), true));
            state.queue.finished();
            state.queue.start().expect("the restore starts")
        };
        assert!(restore.restore && restore.serial == 3);
        assert_eq!(
            material.take_outcomes(),
            [MaterialOutcome::Retired { serial: 4 }]
        );
        // Until the restore resolves valid, nothing replaces the built-in pipeline.
        let mut pending = candidate(3, (2, 1), false);
        pending.restore = true;
        material.state().post(pending);
        material.frame_boundary(&mut held, (2, 1));
        assert!(held.is_none());
        assert!(material.restoring());
        assert_eq!(material.accepted().as_deref(), Some("hooks/moss.wgsl"));
    }

    #[test]
    fn a_failed_compile_spawn_settles_the_jobs_queued_behind_it() {
        let job = |serial, restore| Job {
            hook: hook(),
            serial,
            requested: Instant::now(),
            restore,
        };
        let mut state = State {
            surface: Some((2, 1)),
            latest: 5,
            accepted: Some((hook(), 3)),
            queue: Queue {
                running: true,
                waiting: Some(job(5, false)),
                restore: Some(job(3, true)),
            },
            ..State::default()
        };
        state.spawn_failed(("hooks/moss.wgsl".into(), 4, false), "out of threads");
        let settled: Vec<_> = state.outcomes.iter().map(MaterialOutcome::serial).collect();
        assert_eq!(
            settled,
            [Some(4), None, Some(5)],
            "the failed job, the restore (no request of its own) and the request"
        );
        assert!(
            matches!(&state.outcomes[1], MaterialOutcome::Dropped { name, .. } if name == "hooks/moss.wgsl")
        );
        assert!(state.outcomes.iter().all(|outcome| matches!(outcome,
            MaterialOutcome::Rejected { diagnostics, .. } | MaterialOutcome::Dropped { diagnostics, .. }
                if diagnostics[0].message.contains("failed to start: out of threads"))));
        assert!(!state.queue.running && state.queue.start().is_none());
        assert!(state.accepted.is_none(), "the built-in material draws");
    }

    #[test]
    fn a_ready_request_stops_being_ready_once_it_has_an_outcome() {
        for outcome in [
            MaterialOutcome::Superseded { serial: 4 },
            MaterialOutcome::Retired { serial: 4 },
        ] {
            let material = reload(State {
                ready: Some(4),
                ..State::default()
            });
            material
                .state()
                .report(MaterialOutcome::Superseded { serial: 3 });
            assert_eq!(material.ready(), Some(4), "another request's outcome");
            material.state().report(outcome);
            assert_eq!(material.ready(), None);
        }
    }

    #[test]
    fn an_unconsumed_candidate_replaced_by_a_newer_one_is_superseded() {
        let mut state = State {
            surface: Some((1, 1)),
            latest: 4,
            ..State::default()
        };
        state.post(candidate(4, (1, 1), false));
        state.latest = 5;
        state.post(candidate(5, (1, 1), false));
        assert_eq!(state.outcomes, [MaterialOutcome::Superseded { serial: 4 }]);
        assert_eq!(
            state.candidate.as_ref().map(|candidate| candidate.serial),
            Some(5)
        );
    }

    #[test]
    fn an_accepted_hook_that_fails_on_a_rebuilt_surface_leaves_the_built_in_material() {
        let material = reload(State {
            surface: Some((2, 1)),
            latest: 3,
            accepted: Some((hook(), 3)),
            restoring: Some(candidate(3, (2, 1), true)),
            ..State::default()
        });
        assert!(material.restoring());
        let mut held = None;
        material.frame_boundary(&mut held, (2, 1));
        assert!(held.is_none(), "nothing replaces the built-in pipeline");
        assert_eq!(material.accepted(), None);
        assert!(!material.restoring());
        let outcomes = material.take_outcomes();
        assert!(
            matches!(&outcomes[..], [MaterialOutcome::Dropped { name, diagnostics }]
                if name == "hooks/moss.wgsl" && diagnostics[0].message == "no longer compiles"),
            "{outcomes:?}"
        );
    }

    #[test]
    fn an_unvalidated_restore_keeps_the_accepted_intent_across_another_rebuild() {
        let material = reload(State {
            surface: Some((2, 1)),
            latest: 3,
            accepted: Some((hook(), 3)),
            drawing: true,
            ..State::default()
        });
        let revision = material.revision();
        material.state().rebuilt((2, 2));
        assert!(material.restoring());
        assert!(material.revision() > revision, "a report shows the restore");
        material.state().restoring = Some(candidate(3, (2, 2), false));
        let mut held = None;
        for _ in 0..3 {
            material.frame_boundary(&mut held, (2, 2));
            assert!(held.is_none(), "an unresolved restore never draws");
        }
        assert_eq!(material.accepted().as_deref(), Some("hooks/moss.wgsl"));
        // Replaced again before it resolved: the restore for the old surface is dropped, and
        // the hook stays accepted for the next one.
        material.state().rebuilt((3, 3));
        assert!(material.state().restoring.is_none());
        assert_eq!(material.accepted().as_deref(), Some("hooks/moss.wgsl"));
        assert!(material.restoring());
        assert_eq!(material.take_outcomes(), Vec::<MaterialOutcome>::new());
    }

    #[test]
    fn the_hook_wraps_the_single_material_read_and_follows_the_glue() {
        let point = POINT;
        let scene = format!("fn shade() {{ let material={point}; }}");
        let combined = combine(&scene, "fn cooked_surface() {}").expect("one hook point");
        assert!(combined.text.starts_with(
            "fn shade() { let material=cooked_hooked_material(materials[input.material], input); }\n"
        ));
        assert_eq!(
            &combined.text[combined.hook_offset..],
            "fn cooked_surface() {}"
        );
        let Err(missing) = combine("fn shade() {}", "") else {
            panic!("no hook point");
        };
        assert_eq!(missing, thrum_render::contribution::HookPointError::Missing);
        let Err(repeated) = combine(&format!("{point} {point}"), "") else {
            panic!("two hook points");
        };
        assert_eq!(
            repeated,
            thrum_render::contribution::HookPointError::Duplicate(2)
        );
    }

    /// A hook refused because `scene` has no single hook point.
    fn refused_by_scene(scene: &str, serial: u64, target: (u64, u64)) -> Candidate {
        let mut refused = candidate(serial, target, true);
        let error = combine(scene, "").err().expect("refused");
        refused.refused[0].message =
            format!("{error}; the cooked material hook does not support this scene shader");
        refused
    }

    #[test]
    fn a_scene_without_one_hook_point_keeps_the_accepted_hook_and_recovers_to_built_in() {
        let point = POINT;
        // A request refused on the current surface keeps the accepted hook drawing.
        let material = reload(State {
            surface: Some((2, 1)),
            latest: 4,
            accepted: Some((hook(), 3)),
            drawing: true,
            candidate: Some(refused_by_scene(&format!("{point}{point}"), 4, (2, 1))),
            ..State::default()
        });
        let mut held = None;
        material.frame_boundary(&mut held, (2, 1));
        assert!(held.is_none(), "nothing replaces the accepted pipeline");
        assert_eq!(material.accepted().as_deref(), Some("hooks/moss.wgsl"));
        assert!(!material.restoring());
        let outcomes = material.take_outcomes();
        assert!(
            matches!(&outcomes[..], [MaterialOutcome::Rejected { serial: 4, diagnostics }]
                if diagnostics[0].message.contains("2 `scene material read` hook points")),
            "{outcomes:?}"
        );
        // A rebuilt surface whose shader lost the hook point draws the built-in material
        // and names the missing hook point.
        material.state().rebuilt((2, 2));
        material.state().restoring = Some(refused_by_scene("fn shade() {}", 3, (2, 2)));
        material.frame_boundary(&mut held, (2, 2));
        assert!(held.is_none(), "the built-in material keeps drawing");
        assert_eq!(material.accepted(), None);
        assert!(!material.restoring());
        let outcomes = material.take_outcomes();
        assert!(
            matches!(&outcomes[..], [MaterialOutcome::Dropped { name, diagnostics }]
                if name == "hooks/moss.wgsl"
                    && diagnostics[0].message.starts_with("the scene shader has no `scene material read` hook point")),
            "{outcomes:?}"
        );
    }

    #[test]
    fn offsets_become_hook_lines_and_character_columns() {
        let hook = "fn a() {}\n// é\n  let x = y;\n";
        assert_eq!(locate(hook, 0), Some((1, 1)));
        let y = hook.find('y').expect("y");
        assert_eq!(locate(hook, y), Some((3, 11)));
        let after_accent = hook.find("\n  let").expect("line 3");
        assert_eq!(locate(hook, after_accent), Some((2, 5)));
        assert_eq!(locate(hook, hook.len() + 1), None);
    }

    #[test]
    fn naga_messages_lose_their_combined_source_rendering() {
        let parse = "\nShader 'cooked material hook' parsing error: expected ';', found 'let'\n   ┌─ wgsl:812:5\n   │\n812 │     let\n   │     ^^^ expected ';'\n\n";
        assert_eq!(summary(parse), "expected ';', found 'let'");
        let validation = "\nShader validation error: Function [4] 'cooked_surface' is invalid\n  ┌─ :3:1\n  │\n  = Expression [2] is invalid\n  = Type resolution failed\n";
        assert_eq!(
            summary(validation),
            "Function [4] 'cooked_surface' is invalid; Expression [2] is invalid; Type resolution failed"
        );
        assert_eq!(
            summary("unresolved value 'roughnes'"),
            "unresolved value 'roughnes'"
        );
    }
}
