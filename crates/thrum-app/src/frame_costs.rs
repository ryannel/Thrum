//! What a submitted frame cost, in the shape `thrum mcp`'s `frame_costs` answers with.
//!
//! The SDK's games and the engine's own scenes both draw through a [`FrameHost`], so both fill in the
//! report here: [`declared`] and [`scene`] when the frame is submitted, [`completed`] when its
//! sample arrives. [`thrum_link::costs`] keeps them together and writes the report.

use thrum_link::costs::{
    Choice, Completed, Culled, Gpu, Held, Pass, PassState, Scene, Solid, Sprites, Systems,
};
use thrum_render::{
    capabilities::SunShadowMethod,
    look::Look,
    runtime::{FrameHost, FrameSample, FrameWorld, PicturePart, SceneSource},
    synthetic::{CullMode, CullingReason},
    timing::PassExecution,
};

use crate::profile::attribute_frame_sample;

/// The resolve pass reads timestamps back and is never itself timed.
const RESOLVE: &str = "timestamp query resolve/readback";

/// The graph's declared passes with their timing categories, as a pictured frame runs it.
#[must_use]
pub fn declared<W: FrameWorld, V: SceneSource<W::Page>>(
    host: &FrameHost<W, V>,
) -> Vec<(String, String)> {
    host.scene_graph_variant(true).map_or_else(
        |_| Vec::new(),
        |graph| {
            graph
                .pass_timings()
                .map(|(name, category)| (name.to_owned(), format!("{category:?}")))
                .collect()
        },
    )
}

/// What the running 3D scene chose and holds. `look` is what it asked for.
#[must_use]
pub fn scene<W: FrameWorld, V: SceneSource<W::Page>>(host: &FrameHost<W, V>, look: &Look) -> Scene {
    Scene {
        choices: choices(host, look),
        memory: host
            .memory()
            .into_iter()
            .map(|held| Held {
                owner: held.owner,
                parts: held.parts,
                missing: held.missing,
            })
            .collect(),
        device_bytes: host.device_capabilities().resident_device_bytes(),
    }
}

/// What the running 3D scene chose for each part of its picture, and why it is not what `look` asked for.
#[must_use]
pub fn choices<W: FrameWorld, V: SceneSource<W::Page>>(
    host: &FrameHost<W, V>,
    look: &Look,
) -> Vec<Choice> {
    let mut choices = vec![culling(host), sun_shadows(host)];
    choices.extend(
        host.resolved_look()
            .parts(look)
            .into_iter()
            .map(|part| Choice {
                part: part.part.to_owned(),
                asked: part.asked.to_owned(),
                chosen: part.chosen.to_owned(),
                why: part.why.map(str::to_owned),
            }),
    );
    choices
}

fn culling<W: FrameWorld, V: SceneSource<W::Page>>(host: &FrameHost<W, V>) -> Choice {
    let selection = host.culling_selection();
    let words = |mode| match mode {
        CullMode::Direct => "off: every instance is drawn",
        CullMode::Frustum => "what is outside the view, on the GPU",
        CullMode::Occlusion => "what is outside the view or hidden, on the GPU",
    };
    Choice {
        part: "culling".into(),
        asked: words(selection.requested).into(),
        chosen: words(selection.resolved).into(),
        why: match selection.reason {
            CullingReason::NoCameraCulling => Some("the scene has no camera culling stage"),
            CullingReason::RequestedDirect => Some("the scene asks for no culling"),
            CullingReason::Supported => None,
            CullingReason::UnknownCapabilities => Some("the device did not say what it supports"),
            CullingReason::MissingIndirectExecution => Some("this device has no indirect draws"),
            CullingReason::MissingCompute => Some("this device has no compute shaders"),
        }
        .map(str::to_owned),
    }
}

fn sun_shadows<W: FrameWorld, V: SceneSource<W::Page>>(host: &FrameHost<W, V>) -> Choice {
    let selection = host.shadow_selection();
    let words = |method| match method {
        SunShadowMethod::Maps => "shadow maps",
        SunShadowMethod::Traced => "traced with rays",
    };
    let part = PicturePart::SunShadows;
    let (asked, chosen, why) = match host.draws_part(part) {
        Ok(()) => (
            words(selection.requested_sun),
            words(selection.sun),
            (selection.requested_sun != selection.sun).then_some("this scene draws without rays"),
        ),
        Err(reason) => ("off", "off", Some(reason)),
    };
    Choice {
        part: part.name().into(),
        asked: asked.into(),
        chosen: chosen.into(),
        why: why.map(str::to_owned),
    }
}

fn solid(sample: &FrameSample) -> Solid {
    Solid {
        systems: attribute_frame_sample(sample)
            .map(|cost| Systems {
                span_ns: cost.span_ns,
                alone: cost
                    .exclusive
                    .iter()
                    .map(|one| (one.system.to_string(), one.nanoseconds))
                    .collect(),
                shared: cost
                    .shared
                    .iter()
                    .map(|set| {
                        (
                            set.systems.iter().map(ToString::to_string).collect(),
                            set.nanoseconds,
                        )
                    })
                    .collect(),
                unowned_ns: cost.unassigned_ns,
                idle_ns: cost.uncovered_ns,
            })
            .map_err(|reason| reason.to_string()),
        culling: match sample.camera_culling {
            Some(counts) => Ok(Culled {
                judged: counts.active,
                drawn: counts.drawn,
                depth_first: counts.prepass,
            }),
            None if sample.culling_mode == CullMode::Direct => {
                Err("nothing is culled, so nothing is counted; `choices` says why".into())
            }
            None => Err("the count did not come back with this frame".into()),
        },
        dropped_lights: sample.dropped_light_references as u64,
        clamped_lights: sample.clamped_light_channels,
        clamped_casters: sample.clamped_shadow_casters,
    }
}

fn nanos(duration: std::time::Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

/// A completed sample's numbers, unrounded, with every declared pass classified.
#[must_use]
pub fn completed(sample: &FrameSample, declared: &[(String, String)]) -> Completed {
    let gpu = if !sample.timing_requested {
        Gpu::NotRequested
    } else if sample.timing_fault {
        Gpu::TimingFault
    } else if let Some(timing) = &sample.gpu_pass_ns {
        let endpoints = timing.pass_endpoints();
        let mut passes: Vec<Pass> = timing
            .passes()
            .iter()
            .enumerate()
            .map(|(index, pass)| Pass {
                name: pass.name.to_string(),
                category: format!("{:?}", pass.category),
                state: PassState::Timed(pass.nanoseconds),
                at: endpoints.get(index).map(|at| [at.begin, at.end]),
            })
            .collect();
        for (name, category) in declared
            .iter()
            .map(|(n, c)| (n.as_str(), c.as_str()))
            .chain(std::iter::once((RESOLVE, "Readback")))
        {
            if passes.iter().any(|pass| pass.name == name) {
                continue;
            }
            let state = match timing.execution(name) {
                Some(PassExecution::Timed(ns)) => PassState::Timed(ns),
                Some(PassExecution::Unmeasured) => PassState::Unmeasured,
                Some(PassExecution::Cleared) => PassState::Cleared,
                Some(PassExecution::NotRun) | None => PassState::NotRun,
            };
            passes.push(Pass {
                name: name.to_owned(),
                category: category.to_owned(),
                state,
                at: None,
            });
        }
        Gpu::Timed {
            passes,
            span: timing.timed_pass_span_nanoseconds(),
            submission: timing.frame().map(|frame| frame.submission_order),
        }
    } else {
        Gpu::NoTimestampQueries
    };
    Completed {
        tick: sample.tick,
        submission: sample.submission_order,
        fraction: sample.presentation_alpha,
        extent: sample.render_extent,
        host_counted_ticks: sample.completed_ticks,
        tick_ns: nanos(sample.tick_cpu),
        extract_ns: nanos(sample.extract_cpu),
        upload_ns: nanos(sample.upload_cpu),
        encode_ns: nanos(sample.encode_cpu),
        wall_ns: nanos(sample.wall),
        render_ns: nanos(sample.render_cpu),
        gpu: Some(gpu),
        sprites: sample.sprites.map(|stats| Sprites {
            world_rows: stats.world_rows,
            frame_rows: stats.frame_rows,
            draws: stats.draws,
            shaded_pixels: stats.shaded_pixels,
            pending_sheet_rows: stats.pending_sheet_rows,
            missing_frame_rows: stats.missing_frame_rows,
            world_upload_rows: stats.world_upload_rows,
            world_upload_bytes: stats.world_upload_bytes as u64,
            order_upload_bytes: stats.order_upload_bytes as u64,
        }),
        solid: sample.sprites.is_none().then(|| solid(sample)),
        interface_dropped_rows: sample.interface.map(|stats| stats.dropped_rows),
        uploaded_rows: sample.uploaded_rows,
        uploaded_bytes: sample.uploaded_bytes as u64,
        sheet_generation: sample.sprites.and_then(|stats| stats.sheet_generation),
    }
}
