//! The Mac's and iPhone's output: AUDIO's Apple unit, audible or silenced with a tap.
//!
//! A [`Tap`] (the shell's `--thrum-sound-tap <file>`, set by `thrum run` from `THRUM_SOUND_TAP`) silences
//! the output and keeps its first frames (`--thrum-sound-tap-seconds`, 60 by default). Whenever `<file>.request` appears the game writes the tap's last frames, as many
//! seconds as the request holds or all of them, to `<file>` as little-endian stereo `f32`, and
//! `{"tapped": frames, "record": ..}` with the mix's record to `<file>.json`, so a proof can read what
//! a live shell sent to its device without hearing it.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use thrum_audio::output::{AppleOutput, OutputError, OutputMode};

/// How long a device that refused to come back is left alone.
const RETRY: Duration = Duration::from_secs(1);

/// Whether this process's app is on the screen, which is always so on a Mac.
static ON_SCREEN: AtomicBool = AtomicBool::new(true);

/// The app left the screen, or came back to it. The output stops within a few milliseconds of the
/// first and goes on from where it stopped after the second. An iPhone's shell says so from its
/// own thread, because the game's stands still while the app is away.
#[cfg(target_os = "ios")]
pub(crate) fn on_screen(on: bool) {
    ON_SCREEN.store(on, Ordering::Release);
}

/// AUDIO's output, owned and serviced by its own thread because the unit stays where it opened.
pub(crate) struct Device {
    pub(crate) tapped: bool,
    stop: Arc<AtomicBool>,
    record: Arc<Mutex<String>>,
    thread: Option<JoinHandle<()>>,
}

/// A silenced output's tap: the file a proof reads, and how many seconds it keeps.
#[derive(Clone, Debug)]
pub(crate) struct Tap {
    pub(crate) file: PathBuf,
    pub(crate) seconds: usize,
}

impl Tap {
    /// The tap a shell's launch options ask for, with 60 seconds unless they say otherwise.
    pub(crate) fn new(file: Option<PathBuf>, seconds: Option<usize>) -> Option<Self> {
        file.map(|file| Self {
            file,
            seconds: seconds.unwrap_or(60),
        })
    }
}

impl Device {
    pub(crate) fn new(mix: thrum_audio::Mix, tap: Option<Tap>) -> Self {
        let mode = tap
            .as_ref()
            .map_or(OutputMode::Audible, |tap| OutputMode::Silenced {
                frames: tap.seconds * thrum_audio::SAMPLE_RATE as usize,
            });
        let tap = tap.map(|tap| tap.file);
        Self::serving(move || AppleOutput::new(mix, mode), tap, &ON_SCREEN)
    }

    /// Opens the output this makes on its thread and serves it there.
    fn serving(
        make: impl FnOnce() -> AppleOutput + Send + 'static,
        tap: Option<PathBuf>,
        on_screen: &'static AtomicBool,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let record = Arc::new(Mutex::new(String::new()));
        let thread = std::thread::Builder::new()
            .name("thrum-sound-output".into())
            .spawn({
                let stop = Arc::clone(&stop);
                let record = Arc::clone(&record);
                let tap = tap.clone();
                move || serve(make(), tap.as_deref(), &stop, on_screen, &record)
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
    reason = "a game with no sound device, or whose mix has stopped, says so once and plays on"
)]
fn serve(
    mut output: AppleOutput,
    tap: Option<&Path>,
    stop: &AtomicBool,
    on_screen: &AtomicBool,
    record: &Mutex<String>,
) {
    if let Err(error) = output.open() {
        eprintln!("sound output: {error}");
    }
    let mut playing = true;
    let mut refused: Option<Instant> = None;
    while !stop.load(Ordering::Relaxed) {
        if let Err(error @ OutputError::Fault) = output.service() {
            eprintln!("sound output: {error}. The game plays on without sound.");
        }
        let on = on_screen.load(Ordering::Acquire);
        if on != playing && refused.is_none_or(|at| at.elapsed() >= RETRY) {
            let changed = if on {
                output.resume()
            } else {
                output.suspend()
            };
            // A mix always stops, whatever its device says, but it may not get the device back.
            playing = on && changed.is_ok();
            if let Err(error) = changed {
                if refused.is_none() {
                    eprintln!("sound output: {error}");
                }
                refused = on.then(Instant::now);
            } else {
                refused = None;
            }
        }
        if let Some(tap) = tap {
            let request = tap.with_extension("request");
            if let Ok(seconds) = std::fs::read_to_string(&request) {
                drop(std::fs::remove_file(&request));
                let record = record.lock().map_or_default(|record| record.clone());
                write(&output, tap, &record, seconds.trim().parse::<f64>().ok());
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    output.close();
}

fn write(output: &AppleOutput, path: &Path, record: &str, seconds: Option<f64>) {
    let Some(tap) = output.tap() else {
        return;
    };
    let tapped = tap.samples.len() / 2;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a proof's request is a few seconds"
    )]
    let kept = seconds.map_or(tapped, |seconds| {
        ((seconds.max(0.0) * f64::from(thrum_audio::SAMPLE_RATE)) as usize).min(tapped)
    });
    let mut bytes = Vec::with_capacity(kept * 8);
    for sample in &tap.samples[(tapped - kept) * 2..] {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    let record = if record.is_empty() { "null" } else { record };
    drop(std::fs::write(
        path.with_extension("json"),
        format!("{{\"tapped\":{tapped},\"record\":{record}}}"),
    ));
    let partial = path.with_extension("partial");
    if std::fs::write(&partial, bytes).is_ok() {
        drop(std::fs::rename(&partial, path));
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::{AppleOutput, AtomicBool, Device, Duration, Instant, Ordering};

    /// The flag an iPhone's shell sets stops the output and starts it again.
    #[test]
    fn an_app_off_the_screen_is_quiet_until_it_returns() {
        static ON_SCREEN: AtomicBool = AtomicBool::new(true);
        let (handle, mix) = thrum_audio::Handle::new(thrum_audio::Config::default()).unwrap();
        let make = move || {
            let output = AppleOutput::stand_in(mix);
            output.stand_in_set_device(1, true, true, false);
            output.stand_in_set_default(Some(1), false);
            output
        };
        let _device = Device::serving(make, None, &ON_SCREEN);
        let wait = |pulling: bool| {
            let since = Instant::now();
            while handle.record().pulling != pulling {
                assert!(since.elapsed() < Duration::from_secs(5), "{pulling}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        wait(true);
        for _ in 0..2 {
            ON_SCREEN.store(false, Ordering::Release);
            wait(false);
            ON_SCREEN.store(true, Ordering::Release);
            wait(true);
        }
    }
}
