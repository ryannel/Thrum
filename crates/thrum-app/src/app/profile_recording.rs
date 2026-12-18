//! Optional developer evidence sink. It observes the shell's samples and actual panel.
use std::{fs::OpenOptions, io::Write, path::PathBuf, time::Duration};
use thrum_controls::{Controls, macos::MacPanel};
use thrum_render::runtime::FrameSample;

pub(super) struct Recording {
    directory: PathBuf,
    saved: Duration,
    detailed: bool,
    /// Elapsed seconds at each presented frame since the last saved record.
    presents: Vec<f64>,
}

/// The window's surface counters at one record, cumulative since the window opened.
pub(super) struct Surface {
    /// Display-link callbacks, render callbacks and presented frames.
    pub(super) counts: [u64; 3],
    pub(super) acquisitions: u64,
    pub(super) occluded: u64,
    pub(super) timed_out: u64,
    pub(super) extent: [u32; 2],
    pub(super) scale: Option<f64>,
    /// The window's content size in points.
    pub(super) points: Option<[f64; 2]>,
}

impl Recording {
    pub(super) fn from_environment() -> Option<Self> {
        std::env::var_os("THRUM_PROFILE_OUTPUT").map(|path| Self {
            directory: path.into(),
            saved: Duration::ZERO,
            detailed: std::env::var("THRUM_PROFILE_DETAIL").as_deref() != Ok("compact"),
            presents: Vec::new(),
        })
    }

    /// Note a presented frame; the next saved record lists it.
    pub(super) fn presented(&mut self, now: Duration) {
        self.presents.push(now.as_secs_f64());
    }

    pub(super) fn observe(
        &mut self,
        now: Duration,
        samples: &[FrameSample],
        controls: &Controls,
        panel: Option<&MacPanel>,
        surface: &Surface,
    ) -> Result<(), String> {
        if now.saturating_sub(self.saved) < Duration::from_millis(250) {
            return Ok(());
        }
        self.saved = now;
        std::fs::create_dir_all(&self.directory).map_err(|e| e.to_string())?;
        let frames: Vec<_> = samples.iter().rev().take(120).map(|s| serde_json::json!({
            "submission": s.submission_order, "timed": s.timing_requested,
            "tick":s.tick,"completed_ticks":s.completed_ticks,
            "tick_us": s.tick_cpu.as_secs_f64() * 1e6,
            "extract_us": s.extract_cpu.as_secs_f64() * 1e6,
            "upload_us":s.upload_cpu.as_secs_f64() * 1e6,
            "uploaded_rows":s.uploaded_rows,"uploaded_bytes":s.uploaded_bytes,
            "encode_us": s.encode_cpu.as_secs_f64() * 1e6,
            "render_us": s.render_cpu.as_secs_f64() * 1e6,
            "gpu": self.detailed.then(|| s.gpu_pass_ns.as_ref().map(|p| p.passes().iter().map(|p| (p.name.to_string(), p.nanoseconds / 1e6)).collect::<Vec<_>>())),
        })).collect();
        let model = if self.detailed {
            Some(
                serde_json::from_str::<serde_json::Value>(&controls.describe_json())
                    .map_err(|e| e.to_string())?,
            )
        } else {
            None
        };
        let counts = surface.counts;
        // Wall time lets an outside observer place this record in its own interval.
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |since| since.as_secs_f64());
        let record = serde_json::json!({"elapsed":now.as_secs_f64(),"unix":unix,"model":model,"frames":frames,
            "display_link_callbacks":counts[0],"render_callbacks":counts[1],"present_calls":counts[2],
            "drawable_acquisitions":surface.acquisitions,"acquisitions_occluded":surface.occluded,
            "acquisitions_timed_out":surface.timed_out,"surface_extent":surface.extent,
            "scale":surface.scale,"points":surface.points,"presents":std::mem::take(&mut self.presents)});
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.directory.join("samples.jsonl"))
            .map_err(|e| e.to_string())?;
        writeln!(log, "{record}").map_err(|e| e.to_string())?;
        let request = self.directory.join("capture");
        if let Ok(label) = std::fs::read_to_string(&request)
            && !label.is_empty()
            && label
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        {
            let png = panel
                .ok_or("profiler recording needs a panel")?
                .render_png()
                .map_err(|error| error.to_string())?;
            std::fs::write(self.directory.join(format!("{label}.png")), png)
                .map_err(|e| e.to_string())?;
            std::fs::remove_file(request).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
