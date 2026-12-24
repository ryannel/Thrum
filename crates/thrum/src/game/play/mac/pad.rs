//! The Mac shell's pad route: the first connected gamepad through GameController, rumble through
//! its haptics, neither of them in a run without a window, and for proof a scripted pad and a trace
//! of what the route read and played.
//!
//! `thrum run --mac --pad-script FILE` names a JSON file of steps, each `{"frame": N, "connected": true,
//! "buttons": ["SOUTH"], "axes": {"RIGHT_STICK_X": 1.0}}`; from a step's frame onward the route
//! reads that state in place of the device. `--pad-trace FILE` names a JSON-lines file that records
//! each change of reading and each rumble pulse with the frame it happened on.

use std::{fs::File, io::Write as _, path::PathBuf};

use crate::{__derive::PadReading, Pad, frame::RumblePulse, game::play::hosted::PadRoute};

#[derive(serde::Deserialize)]
struct Step {
    frame: u64,
    #[serde(default = "connected")]
    connected: bool,
    #[serde(default)]
    buttons: Vec<String>,
    #[serde(default)]
    axes: std::collections::BTreeMap<String, f32>,
}

const fn connected() -> bool {
    true
}

#[derive(serde::Deserialize)]
struct Script {
    steps: Vec<Step>,
}

/// A proof run's scripted pad and trace files, from the launch options.
#[derive(Default)]
pub(super) struct PadProof {
    pub(super) script: Option<PathBuf>,
    pub(super) trace: Option<PathBuf>,
}

pub(super) struct MacPad {
    /// The pads on this Mac, for a game with a window.
    device: Option<thrum_app::gamepad::Gamepads>,
    script: Vec<(u64, PadReading)>,
    trace: Option<File>,
    frame: u64,
    last: Option<PadReading>,
}

#[expect(
    clippy::print_stderr,
    reason = "a proof script or trace that cannot be used is reported without stopping play"
)]
impl MacPad {
    pub(super) fn open(proof: &PadProof, devices: bool) -> Self {
        let script = proof
            .script
            .as_deref()
            .map_or_default(|path| match load(path) {
                Ok(script) => script,
                Err(error) => {
                    eprintln!("thrum: pad script {}: {error}", path.display());
                    Vec::new()
                }
            });
        let trace = proof.trace.as_deref().and_then(|path| {
            File::create(path)
                .inspect_err(|error| eprintln!("thrum: pad trace {}: {error}", path.display()))
                .ok()
        });
        Self {
            device: devices.then(thrum_app::gamepad::Gamepads::default),
            script,
            trace,
            frame: 0,
            last: None,
        }
    }

    fn scripted(&self) -> Option<PadReading> {
        self.script
            .iter()
            .rev()
            .find(|(frame, _)| *frame <= self.frame)
            .map(|(_, reading)| *reading)
    }

    fn record(&mut self, row: &serde_json::Value) {
        if let Some(trace) = &mut self.trace
            && let Err(error) = writeln!(trace, "{row}")
        {
            eprintln!("thrum: pad trace: {error}");
            self.trace = None;
        }
    }
}

fn load(path: &std::path::Path) -> Result<Vec<(u64, PadReading)>, String> {
    let text = std::fs::read_to_string(path).map_err(|error| error.to_string())?;
    let script: Script = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    script
        .steps
        .into_iter()
        .map(|step| {
            let mut reading = PadReading {
                connected: step.connected,
                ..PadReading::default()
            };
            for name in &step.buttons {
                let button = Pad::named(name)
                    .and_then(Pad::button)
                    .ok_or_else(|| format!("unknown pad button {name}"))?;
                reading.set(button, true);
            }
            for (name, value) in &step.axes {
                let axis = Pad::named(name)
                    .and_then(Pad::axis)
                    .ok_or_else(|| format!("unknown pad axis {name}"))?;
                reading.axes[axis] = *value;
            }
            Ok((step.frame, reading))
        })
        .collect()
}

impl PadRoute for MacPad {
    fn read(&mut self) -> PadReading {
        self.frame += 1;
        let reading = self.scripted().unwrap_or_else(|| {
            if let Some(device) = self
                .device
                .as_mut()
                .and_then(thrum_app::gamepad::Gamepads::read)
            {
                return PadReading {
                    connected: true,
                    buttons: device.buttons,
                    axes: device.axes,
                };
            }
            PadReading::default()
        });
        if self.last != Some(reading) {
            self.last = Some(reading);
            let row = serde_json::json!({
                "frame": self.frame,
                "connected": reading.connected,
                "buttons": crate::frame::pad::BUTTONS
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| reading.held(*index))
                    .map(|(_, pad)| pad.name())
                    .collect::<Vec<_>>(),
                "axes": reading.axes,
            });
            self.record(&row);
        }
        reading
    }

    fn rumble(&mut self, pulse: RumblePulse) {
        let scripted = self.scripted().is_some();
        let device = self.device.as_mut().filter(|_| !scripted);
        let played = device.is_some_and(|pads| pads.rumble(pulse.strength, pulse.seconds));
        let row = serde_json::json!({
            "frame": self.frame,
            "rumble": { "strength": pulse.strength, "seconds": pulse.seconds },
            "sink": if scripted { "script" } else { "device" },
            "played": played,
        });
        self.record(&row);
    }
}
