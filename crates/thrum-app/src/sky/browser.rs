//! Kit-owned bindings. A scene registers its ordinary builder through `run`.
use std::{cell::RefCell, rc::Rc, time::Duration};

use thrum_asset::{BrowserFetch, DevClient};
use thrum_asset_gpu::RemoteFeed;
use wasm_bindgen::prelude::*;
use web_sys::HtmlCanvasElement;

use super::{SkyBuildError, SkyGame, StillWorld};
use crate::{
    Config, GameError, InlineWorld,
    web::{ControlTiming, PageGame, PageRuntime, read_exported_store},
};
use thrum_render::capabilities::FIRST_DEVICE_GENERATION;

type Builder = Box<dyn FnOnce() -> Result<SkyGame, SkyBuildError>>;
#[cfg(feature = "browser-capture")]
type CaptureContribution = Box<dyn thrum_render::contribution::SceneContribution>;
thread_local! {
    static BUILDER: RefCell<Option<(Config, Builder)>> = RefCell::new(None);
    static FEED: RefCell<Option<RemoteFeed>> = const { RefCell::new(None) };
}

#[cfg(feature = "browser-capture")]
thread_local! {
    static CAPTURE_REPLACEMENT: RefCell<Option<CaptureContribution>> = const { RefCell::new(None) };
}

/// Stage an example-owned contribution for the browser capture's rebuild event.
#[cfg(feature = "browser-capture")]
pub fn stage_capture_replacement(contribution: CaptureContribution) {
    CAPTURE_REPLACEMENT.with(|slot| slot.replace(Some(contribution)));
}

/// Register the scene's builder. The page fetches assets before invoking it.
pub fn run(config: Config, build: impl FnOnce() -> Result<SkyGame, SkyBuildError> + 'static) {
    BUILDER.with(|slot| *slot.borrow_mut() = Some((config, Box::new(build))));
}

pub(super) fn feed() -> Result<RemoteFeed, String> {
    FEED.with(|slot| {
        slot.borrow().clone().ok_or_else(|| {
            "asset store has no fetched publication; start with ./dev starter --web".into()
        })
    })
}

impl InlineWorld for StillWorld {
    fn pause(&mut self) -> Result<(), GameError> {
        StillWorld::pause(self);
        Ok(())
    }
    fn resume(&mut self, now: Duration) -> Result<(), GameError> {
        StillWorld::resume(self, now);
        Ok(())
    }
}

/// One kit scene, sharing the native controls and sky model.
#[wasm_bindgen]
pub struct BrowserScene {
    page: PageGame<SkyGame>,
    kept: Option<(u64, String)>,
    config: Config,
    transport_error: Rc<RefCell<Option<String>>>,
}

/// Fetch verified cooked products, then prepare the registered scene on the web shell.
#[wasm_bindgen]
/// # Errors
/// Reports asset, input, clock or graphics failures with their cause.
pub async fn create_scene(
    canvas: HtmlCanvasElement,
    origin: String,
) -> Result<BrowserScene, JsValue> {
    let mut client = DevClient::new(BrowserFetch, &origin).map_err(js)?;
    let generation = client
        .poll()
        .await
        .map_err(|error| js(asset_error(&origin, error)))?
        .ok_or_else(|| js("asset store has no publication; cook the scene's assets and restart ./dev starter --web"))?;
    let feed = RemoteFeed::new(generation);
    use_store(feed.clone());
    let scene = prepare(canvas).await?;
    let polling_error = Rc::clone(&scene.transport_error);
    // The client lives in this detached loop, with exactly one outstanding long poll.
    wasm_bindgen_futures::spawn_local(async move {
        loop {
            match client.poll().await {
                Ok(Some(generation)) => feed.publish(generation),
                Ok(None) => {}
                Err(error) => {
                    *polling_error.borrow_mut() = Some(format!(
                        "{}; check the store URL and restart the scene command",
                        asset_error(&origin, error)
                    ));
                    break;
                }
            }
        }
    });
    Ok(scene)
}

/// Prepare the registered scene for a release page. Its cooked store, if it has one, is read once
/// from the publication record at `store` and never asked again.
#[wasm_bindgen]
/// # Errors
/// Reports asset, input, clock or graphics failures with their cause.
pub async fn open_scene(
    canvas: HtmlCanvasElement,
    store: Option<String>,
) -> Result<BrowserScene, JsValue> {
    if let Some(publication) = store {
        let feed = read_exported_store(&publication)
            .await
            .map_err(|error| js(asset_error(&publication, error)))?;
        use_store(feed);
    }
    prepare(canvas).await
}

/// Give scenes built after this call the cooked store their meshes come from. A scene with a
/// `create_game_scene` of its own calls it with what [`read_exported_store`] returned.
pub fn use_store(feed: RemoteFeed) {
    FEED.with(|slot| *slot.borrow_mut() = Some(feed));
}

async fn prepare(canvas: HtmlCanvasElement) -> Result<BrowserScene, JsValue> {
    let (config, build) = BUILDER
        .with(|slot| slot.borrow_mut().take())
        .ok_or_else(|| js("scene builder was not registered; rebuild with ./dev starter --web"))?;
    let page = PageGame::new(
        canvas,
        FIRST_DEVICE_GENERATION,
        build().map_err(js)?,
        ControlTiming::FrameSnapshot,
    )
    .await
    .map_err(js)?;
    Ok(BrowserScene {
        page,
        kept: None,
        config,
        transport_error: Rc::new(RefCell::new(None)),
    })
}

impl BrowserScene {
    fn page_runtime(&self) -> &dyn PageRuntime {
        &self.page
    }

    fn page_runtime_mut(&mut self) -> &mut dyn PageRuntime {
        &mut self.page
    }
}

crate::export_page_methods!(BrowserScene);

#[wasm_bindgen]
impl BrowserScene {
    /// The scene title declared by its creator.
    pub fn title(&self) -> String {
        self.config.window_title.to_owned()
    }

    /// The newest ambient occlusion observation as JSON: the requested and resolved method,
    /// radius and fallback reason, the newest completed frame and its summed AO GPU duration
    /// in nanoseconds (`null` while GPU time is not requested).
    pub fn ambient_occlusion_info(&self) -> String {
        let report = self.page.game.observe_ambient_occlusion().report();
        let selection = report.selection;
        let method = |method: Option<super::AmbientOcclusionMethod>| {
            method.map_or_else(|| "null".to_owned(), |method| format!("\"{method:?}\""))
        };
        let preferred = match selection.requested {
            super::AmbientOcclusionRequest::Off => "null".to_owned(),
            super::AmbientOcclusionRequest::Radius { preferred, .. } => method(Some(preferred)),
        };
        let number =
            |value: Option<f64>| value.map_or_else(|| "null".to_owned(), |v| v.to_string());
        format!(
            "{{\"prepared\":{},\"requested\":{preferred},\"method\":{},\"radius\":{},\"fallback\":{},\"completed\":{},\"ao_gpu_ns\":{},\"frames\":{}}}",
            report.prepared,
            method(selection.method),
            number(selection.radius.map(f64::from)),
            selection
                .fallback
                .map_or_else(|| "null".to_owned(), |reason| format!("\"{reason:?}\"")),
            report
                .completed
                .map_or_else(|| "null".to_owned(), |order| order.to_string()),
            number(report.ao_gpu_ns),
            report.frames,
        )
    }

    /// The prepared scene's global illumination selection, as the native observer reports it,
    /// or `None` before a scene is prepared.
    pub fn global_illumination_info(&self) -> String {
        format!(
            "{:?}",
            self.page.game.observe_global_illumination().selection()
        )
    }

    /// The prepared scene's reflections selection, as the native observer reports it, or
    /// `None` before a scene is prepared.
    pub fn reflections_info(&self) -> String {
        format!("{:?}", self.page.game.observe_reflections().selection())
    }

    /// Stage a scene quality control, such as `atmosphere.reflection filter`, for the next frame.
    /// # Errors
    /// Refuses an unknown control or a value outside its declared range.
    pub fn set_quality(&mut self, name: &str, value: u32) -> Result<(), JsValue> {
        self.page.shell.set_quality_knob(name, value).map_err(js)
    }

    /// Current content generation and every fresh refusal, for the page's live status.
    pub fn report(&mut self) -> String {
        if let Some(fault) = self.page.shell.graphics_fault() {
            if self.page.shell.recovering() {
                return "Replacing graphics device; the scene and clock are retained".into();
            }
            return format!(
                "Graphics device unavailable: {fault}; use Recover graphics to create a new device"
            );
        }
        let content = self.page.game.poll_status();
        let kept = self.page.game.poll_kept();
        if let Some((generation, _)) = kept.last() {
            let message = kept.iter().map(|(generation, error)| {
                format!("Generation {generation} stays drawn. {error}; fix the named asset and save it again")
            }).collect::<Vec<_>>().join("\n");
            self.kept = Some((*generation, message));
        }
        if let Some(super::ContentStatus::Drawn(current)) = &content
            && self.kept.as_ref().is_some_and(|(held, _)| current > held)
        {
            self.kept = None;
        }
        let content = match content {
            Some(super::ContentStatus::Drawn(generation)) => {
                format!("Cooked generation {generation} drawn")
            }
            Some(super::ContentStatus::Failed(error)) => {
                format!("Asset load failed: {error}")
            }
            _ => "Cooked assets loading; keep this page open".into(),
        };
        let refusal = self
            .kept
            .as_ref()
            .map_or("", |(_, message)| message.as_str());
        let transport = self.transport_error.borrow();
        format!(
            "{content}. {refusal} {}",
            transport.as_deref().unwrap_or_default()
        )
    }
}

#[cfg(feature = "browser-capture")]
#[wasm_bindgen]
impl BrowserScene {
    /// Device generation and the latest submitted clock on that device.
    /// The clock fields are zero until the device submits its first frame.
    pub fn frame_info(&self) -> String {
        let status = self.page.shell.status();
        let clock = self.page.shell.host().last_submitted_clock();
        format!(
            "generation={} recovered={} presented={} tick={} alpha={} submission={}",
            status.generation,
            status.recovered,
            status.presented,
            clock.map_or(0, |frame| frame.tick),
            clock.map_or(0.0, |frame| frame.presentation_alpha),
            clock.map_or(0, |frame| frame.submission_order),
        )
    }
    /// Number of submitted images omitted by the bounded observer.
    pub fn capture_omissions(&self) -> u32 {
        u32::try_from(self.page.shell.host().submitted_capture_omissions()).unwrap_or(u32::MAX)
    }
    /// Drain GPU completion callbacks without advancing the scene clock.
    /// # Errors
    /// Reports a device polling fault.
    pub fn frame_ready(&mut self) -> Result<bool, JsValue> {
        self.page.shell.poll_completed().map_err(js)
    }
    /// Hold the drawn scale for a submitted-capture experiment.
    /// # Errors
    /// Refuses an unsupported scale or a scene without portable reconstruction.
    pub fn set_capture_render_scale(&mut self, percent: u32) -> Result<(), JsValue> {
        let scale = thrum_render::synthetic::RenderScale::STEPS
            .into_iter()
            .find(|scale| scale.percent() == percent)
            .ok_or_else(|| js("unknown render scale"))?;
        self.page.shell.set_render_scale(scale).map_err(js)
    }
    /// Mark a discontinuous camera edit made by the capture driver.
    pub fn mark_capture_camera_cut(&mut self) {
        let _ = self.page.shell.source_mut();
    }
    /// Install the example's staged replacement after pending frames drain.
    /// # Errors
    /// Reports a polling fault, missing replacement or contribution preparation failure.
    pub fn replace_capture_contribution(&mut self) -> Result<bool, JsValue> {
        self.page.shell.poll_completed().map_err(js)?;
        if self.page.shell.host().pending_frames() != 0 {
            return Ok(false);
        }
        let contribution = CAPTURE_REPLACEMENT
            .with(RefCell::take)
            .ok_or_else(|| js("the scene did not stage a capture replacement"))?;
        self.page
            .shell
            .set_scene_contribution(contribution)
            .map_err(js)?;
        Ok(true)
    }
    /// Enable the qualified submitted-output tap for a fixed capture.
    /// # Errors
    /// Reports asset, input, clock or graphics failures with their cause.
    pub fn begin_capture(&mut self) -> Result<(), JsValue> {
        self.page
            .shell
            .begin_submitted_capture_with_limits(
                1,
                thrum_render::runtime::CaptureLimits {
                    byte_allowance: 256 * 1024 * 1024,
                    ..Default::default()
                },
            )
            .map_err(js)
    }
    /// One submitted image's pixels, with its source identity recorded separately.
    /// # Errors
    /// Reports asset, input, clock or graphics failures with their cause.
    pub fn capture(&mut self) -> Result<JsValue, JsValue> {
        let Some(image) = self.page.shell.next_submitted_image().map_err(js)? else {
            return Ok(JsValue::NULL);
        };
        let value = js_sys::Object::new();
        js_sys::Reflect::set(
            &value,
            &js("frame"),
            &js(format!(
                "tick={} alpha={} submission={} observation={:.9} history_current={} history_previous={} render_width={} render_height={}",
                image.sample.tick,
                image.sample.presentation_alpha,
                image.sample.submission_order,
                image.sample.observation.as_secs_f64(),
                image.sample.history_identity[0],
                image.sample.history_identity[1],
                image.sample.render_extent[0],
                image.sample.render_extent[1],
            )),
        )?;
        js_sys::Reflect::set(
            &value,
            &js("rgba"),
            &js_sys::Uint8Array::from(image.rgba.as_slice()),
        )?;
        if let Some(words) = image.exposure_gpu_words {
            js_sys::Reflect::set(
                &value,
                &js("exposure_words"),
                &js_sys::Uint32Array::from(words.as_slice()),
            )?;
        }
        js_sys::Reflect::set(
            &value,
            &js("identity"),
            &js(format!(
                "session={} submission={} presented={} source={:?} history={} device={} elapsed={:?}",
                image.session,
                image.sample.submission_order,
                image.sample.surface_presented,
                image.source,
                image.history_epoch,
                image.device_generation,
                image.submitted_elapsed
            )),
        )?;
        self.page.shell.recycle_submitted_image(image);
        Ok(value.into())
    }
    /// Stop readback work.
    pub fn end_capture(&mut self) {
        self.page.shell.end_submitted_capture();
    }
    /// Enable or disable GPU pass timestamping and frame cost observation for diagnostics.
    pub fn set_timing_requested(&mut self, enabled: bool) {
        self.page.shell.set_timing_enabled(enabled);
    }
    /// Inspect the shell's bounded history after a run. Keep formatting
    /// and storage inspection off the frame path, including when timestamps
    /// and the submitted-image tap were both disabled. Returns null
    /// while completion callbacks or diagnostic readbacks are pending.
    /// # Errors
    /// Reports device polling or result construction failure.
    pub fn frame_observations(&mut self) -> Result<JsValue, JsValue> {
        use std::fmt::Write as _;
        let shell = &mut self.page.shell;
        shell.poll_completed().map_err(js)?;
        if shell.host().pending_frames() != 0 {
            return Ok(JsValue::NULL);
        }
        let host = shell.host();
        let value = js_sys::Object::new();
        js_sys::Reflect::set(&value, &js("storage"), &js(host.storage_report()))?;
        js_sys::Reflect::set(
            &value,
            &js("reconstruction"),
            &js(format!("{:?}", host.reconstruction())),
        )?;
        let mut frames = String::from("[");
        for (i, sample) in shell.samples().iter().enumerate() {
            if i > 0 {
                frames.push(',');
            }
            let _ = write!(
                frames,
                "{{\"tick\":{},\"wall_ms\":{},\"render_cpu_ms\":{},\"tick_cpu_ms\":{},\"timing_requested\":{},\"timing_fault\":{}",
                sample.tick,
                sample.wall.as_secs_f64() * 1000.,
                sample.render_cpu.as_secs_f64() * 1000.,
                sample.tick_cpu.as_secs_f64() * 1000.,
                sample.timing_requested,
                sample.timing_fault
            );
            write_frame(&mut frames, sample);
            frames.push('}');
        }
        frames.push(']');
        js_sys::Reflect::set(&value, &js("samples"), &js_sys::JSON::parse(&frames)?)?;
        Ok(value.into())
    }
    /// Latest completed frame's GPU pass timings, CPU cost and animation stats as JSON.
    pub fn timing_info(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::from("{");
        let period = self.page.shell.timestamp_period_ns();
        let _ = write!(out, "\"timestamp_period_ns\":{period}");
        if let Some(cost) = self.page.shell.frame_cost() {
            let cpu_ms = cost.acquire.unwrap_or(0.0)
                + cost.submit.unwrap_or(0.0)
                + cost.present.unwrap_or(0.0)
                + cost.completion.unwrap_or(0.0);
            let _ = write!(out, ",\"frame_cpu_ms\":{cpu_ms}");
        }
        if let Some(sample) = self.page.shell.observed_frame() {
            write_frame(&mut out, sample);
        }
        if let Some(stats) = &self.page.game.cooked_stats
            && let Ok(guard) = stats.lock()
        {
            let _ = write!(
                out,
                ",\"cooked\":{{\"draw_path\":\"{:?}\",\"mesh_stage_draws\":{},\"indexed_indirect_draws\":{},\"indexed_direct_draws\":{},\"submitted_rigid_meshes\":{},\"culled_rigid_meshes\":{},\"submitted_rigid_triangles\":{},\"main_meshlet_cull_dispatches\":{},\"meshlet_compute_cull\":{},\"secondary_views\":{},\"history\":{}}}",
                guard.draw_path,
                guard.mesh_stage_draws,
                guard.indexed_indirect_draws,
                guard.indexed_direct_draws,
                guard.submitted_rigid_meshes,
                guard.culled_rigid_meshes,
                guard.submitted_rigid_triangles,
                guard.main_meshlet_cull_dispatches,
                guard.meshlet_compute_cull,
                guard.secondary_draw_paths.len(),
                guard.last_frame_history.unwrap_or(false),
            );
            if let Some(f) = &guard.foliage_draws {
                let (sec_draws, sec_instances) = f
                    .secondary_views
                    .first()
                    .map_or((0, 0), |v| (v.geometry_draws, v.instances));
                let _ = write!(
                    out,
                    ",\"foliage\":{{\"forward\":{},\"cutout\":{},\"instances\":{},\"secondary_draws\":{},\"secondary_instances\":{}}}",
                    f.forward, f.cutout, f.instances, sec_draws, sec_instances,
                );
            }
            let a = guard.animation;
            let path = a.skinning_path.map_or("none", |p| p.as_str());
            let _ = write!(
                out,
                ",\"animation\":{{\"skinning_path\":\"{path}\",\"skin_compute_dispatches\":{},\"instances\":{},\"near\":{},\"mid\":{},\"far\":{},\"joints\":{},\"sampled_joints\":{},\"palette_bytes\":{},\"record_bytes\":{},\"main_instances\":{},\"secondary_instances\":{},\"main_draws\":{},\"secondary_draws\":{},\"main_shadow_draws\":{},\"secondary_shadow_draws\":{},\"far_poses\":{},\"far_palette_bytes\":{}}}",
                a.skin_compute_dispatches,
                a.instances,
                a.near_instances,
                a.mid_instances,
                a.far_instances,
                a.joints,
                a.sampled_joints,
                a.palette_bytes,
                a.record_bytes,
                a.main_instances,
                a.secondary_instances,
                a.main_draws,
                a.secondary_draws,
                a.main_shadow_draws,
                a.secondary_shadow_draws,
                a.far_poses,
                a.far_palette_bytes,
            );
        }
        out.push('}');
        out
    }
}
#[cfg(feature = "browser-capture")]
fn write_frame(out: &mut String, sample: &thrum_render::runtime::FrameSample) {
    use std::fmt::Write as _;
    let _ = write!(
        out,
        ",\"submission\":{},\"extent\":[{},{}]",
        sample.submission_order, sample.render_extent[0], sample.render_extent[1]
    );
    if let Some(timings) = &sample.gpu_pass_ns {
        let _ = write!(out, ",\"gpu_sum_ns\":{}", timings.sum());
        if let Some(span) = timings.timed_pass_span_nanoseconds() {
            let _ = write!(out, ",\"gpu_span_ns\":{span}");
        }
        out.push_str(",\"gpu_passes\":{");
        for (index, pass) in timings.passes().iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            let escaped = pass.name.replace('\\', "\\\\").replace('"', "\\\"");
            let _ = write!(out, "\"{escaped}\":{}", pass.nanoseconds);
        }
        out.push('}');
    }
}

fn js(error: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&error.to_string())
}

fn asset_error(origin: &str, error: thrum_asset::AssetError) -> String {
    let cause = match error {
        thrum_asset::AssetError::Transport(_) => "fetch request did not complete".to_owned(),
        error => error.to_string(),
    };
    format!("asset store {origin}: {cause}")
}
