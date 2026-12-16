//! Frozen-world route checkpoints from the same submission that wrote the surface.
use super::{Driver, EXTENT, SceneCaptureRequest, motion};
use crate::host::GameHost as _;
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};
use thrum_render::{
    capabilities::{AmbientOcclusionMethod, DeviceCapabilities},
    runtime::CaptureLimits,
    synthetic::CaptureSource,
};

pub(super) fn record(
    driver: &mut Driver,
    capabilities: &DeviceCapabilities,
    directory: &Path,
    files: &[PathBuf],
    request: &SceneCaptureRequest,
    content: Option<&Mutex<thrum_asset_gpu::CookedStats>>,
) -> Result<(), String> {
    if let Some(display) = request.still_governor
        && !driver.host_mut().enable_governor(display)
    {
        return Err("the prepared exit scene refused the still governor".to_owned());
    }
    let headroom = request.edr_headroom;
    let source = if headroom.is_some() {
        CaptureSource::Edr
    } else if request.source.as_deref() == Some("submitted-linear") {
        CaptureSource::SceneLinear
    } else {
        CaptureSource::Sdr
    };
    let target = motion::CaptureTarget::new(EXTENT);
    driver
        .host_mut()
        .set_display_headroom(headroom.unwrap_or(1.0));
    let mut records = Vec::new();
    for path in files {
        let (_, applied) = super::apply_still(
            driver.host_mut(),
            path,
            thrum_render::synthetic::DisplayOverlay::Off,
        )?;
        if source == CaptureSource::Sdr {
            driver
                .host_mut()
                .set_display_overlay(thrum_render::synthetic::DisplayOverlay::Undithered);
        }
        let settled_occlusion = request.source.as_deref() == Some("submitted-settled-sdr")
            && driver.host().ambient_occlusion_selection().method
                == Some(AmbientOcclusionMethod::ScreenSpace);
        if settled_occlusion {
            // The overlay edit resets view history. Prime the ordinary surface
            // only after it and the preset have both been applied.
            super::super::settle_still_occlusion(driver)?;
        }
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("still route name must be UTF-8")?
            .trim_end_matches(".params.json");
        let session = u64::try_from(records.len()).map_err(|error| error.to_string())?;
        driver.host_mut().enable_submitted_capture_from(
            session,
            CaptureLimits::default(),
            source,
        )?;
        let report = if settled_occlusion {
            driver.step()
        } else {
            driver.step_at(Duration::ZERO)
        }
        .map_err(|error| error.to_string())?;
        if !report.surface_presented || report.dropped_view {
            return Err(format!("still route refused {name}: {report:?}"));
        }
        let submission = driver.last_submission().ok_or("still was not submitted")?;
        let host = driver.host_mut();
        let image = target.submitted_image(host, submission, source)?;
        let suffix = if source == CaptureSource::Sdr {
            "rgba8"
        } else {
            "rgba16f"
        };
        let file = format!("{name}.{suffix}");
        std::fs::write(directory.join(&file), &image.rgba).map_err(|error| error.to_string())?;
        let [pitch, yaw] = host.camera_orientation();
        let (cooked_generation, cooked_root) = content
            .and_then(|stats| {
                let stats = stats.lock().ok()?;
                Some((
                    stats.drawn,
                    stats.drawn_manifest_hash.map(|hash| hash.to_string()),
                ))
            })
            .unwrap_or_default();
        records.push(serde_json::json!({
            "file": file, "name": name, "source_tick": image.source.tick, "epoch": image.source.epoch,
            "submission": submission, "presenter_generation": image.presenter_generation,
            "exposure": image.exposure_gpu_words, "headroom": host.display_headroom(),
            "time_of_day": host.time_of_day(), "pitch": pitch, "yaw": yaw,
            "changed": applied.changed, "unchanged": applied.unchanged,
            "occlusion_settle_frames": settled_occlusion.then_some(
                thrum_render::synthetic::SCREEN_OCCLUSION_SETTLE_FRAMES),
            "surface_presented": image.sample.surface_presented, "source": format!("{:?}", image.pixel_source),
            "cooked_generation": cooked_generation, "cooked_root": cooked_root,
        }));
        host.recycle_submitted_image(image);
        host.disable_submitted_capture();
    }
    let host = driver.host();
    let manifest = serde_json::json!({
        "adapter": capabilities.adapter().name,
        "backend": format!("{:?}", capabilities.adapter().backend),
        "recipe": format!("{:?}", capabilities.recipe()),
        "extent": EXTENT,
        "reconstruction": format!("{:?}", host.reconstruction()),
        "culling": format!("{:?}", host.camera_culling()),
        "governor": host.governor_frame().is_some(),
        "mode": "still",
        "headroom": headroom,
        "stills": records,
    });
    let bytes = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
    std::fs::write(directory.join("stills.json"), bytes).map_err(|error| error.to_string())
}
