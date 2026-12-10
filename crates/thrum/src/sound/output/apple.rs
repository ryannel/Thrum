//! The Mac's and iPhone's output: AUDIO's Apple unit, audible or silenced with a tap.
//!
//! `THRUM_SOUND_TAP=<file>` silences the output and keeps its first frames (`THRUM_SOUND_TAP_SECONDS`,
//! 60 by default). The game writes them, with the mix's record, whenever `<file>.request` appears,
//! so a proof can read what a live shell sent to its device without hearing it.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

use thrum_audio::output::{AppleOutput, OutputMode};

/// AUDIO's output, owned and serviced by its own thread because the unit stays where it opened.
pub(crate) struct Device {
    pub(crate) tapped: bool,
    stop: Arc<AtomicBool>,
    record: Arc<Mutex<String>>,
    thread: Option<JoinHandle<()>>,
}

impl Device {
    pub(crate) fn new(mix: thrum_audio::Mix) -> Self {
        let tap = std::env::var_os("THRUM_SOUND_TAP").map(PathBuf::from);
        let seconds = std::env::var("THRUM_SOUND_TAP_SECONDS")
            .ok()
            .and_then(|seconds| seconds.parse::<usize>().ok())
            .unwrap_or(60);
        let mode = if tap.is_some() {
            OutputMode::Silenced {
                frames: seconds * thrum_audio::SAMPLE_RATE as usize,
            }
        } else {
            OutputMode::Audible
        };
        let stop = Arc::new(AtomicBool::new(false));
        let record = Arc::new(Mutex::new(String::new()));
        let thread = std::thread::Builder::new()
            .name("thrum-sound-output".into())
            .spawn({
                let stop = Arc::clone(&stop);
                let record = Arc::clone(&record);
                let tap = tap.clone();
                move || serve(AppleOutput::new(mix, mode), tap.as_deref(), &stop, &record)
            })
            .ok();
        Self {
            tapped: tap.is_some(),
            stop,
            record,
            thread,
        }
    }

    /// The mix's record as JSON, written beside the tap.
    pub(crate) fn set_record(&self, record: String) {
        if let Ok(mut held) = self.record.lock() {
            *held = record;
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            drop(thread.join());
        }
    }
}

#[expect(
    clippy::print_stderr,
    reason = "a game with no sound device says so once and plays on"
)]
fn serve(mut output: AppleOutput, tap: Option<&Path>, stop: &AtomicBool, record: &Mutex<String>) {
    if let Err(error) = output.open() {
        eprintln!("sound output: {error}");
    }
    while !stop.load(Ordering::Relaxed) {
        output.service().ok();
        if let Some(tap) = tap {
            let request = tap.with_extension("request");
            if request.exists() {
                drop(std::fs::remove_file(&request));
                let record = record
                    .lock()
                    .map(|record| record.clone())
                    .unwrap_or_default();
                write(&output, tap, &record);
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    output.close();
}

fn write(output: &AppleOutput, path: &Path, record: &str) {
    let Some(tap) = output.tap() else {
        return;
    };
    let mut bytes = Vec::with_capacity(tap.samples.len() * 4);
    for sample in &tap.samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    drop(std::fs::write(path.with_extension("json"), record));
    let partial = path.with_extension("partial");
    if std::fs::write(&partial, bytes).is_ok() {
        drop(std::fs::rename(&partial, path));
    }
}
