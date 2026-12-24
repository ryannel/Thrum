//! The Mac shell's pad route: every connected gamepad through GameController, rumble through
//! their haptics, neither of them in a run without a window, and for proof scripted pads and a
//! trace of what the route read and played.
//!
//! `thrum run --mac --pad-script FILE` names a JSON file of steps, each `{"frame": N, "pad": 1,
//! "connected": true, "buttons": ["SOUTH"], "axes": {"RIGHT_STICK_X": 1.0}}`; from a step's frame
//! onward that pad, the first unless it says, reads so, and no device does. `--pad-trace FILE` names
//! a JSON-lines file that records each change of reading and each rumble pulse with the frame it
//! happened on.

use std::{fs::File, io::Write as _, path::PathBuf};

use crate::{__derive::PadReading, Pad, PadId, frame::RumblePulse, game::play::hosted::PadRoute};

#[derive(serde::Deserialize)]
struct Step {
    frame: u64,
    #[serde(default = "first")]
    pad: u64,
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

const fn first() -> u64 {
    1
}

/// What one pad reads from a frame onward.
struct Scripted {
    frame: u64,
    pad: PadId,
    reading: PadReading,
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
    script: Vec<Scripted>,
    trace: Option<File>,
    frame: u64,
    last: Vec<(PadId, PadReading)>,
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
            last: Vec::new(),
        }
    }

    /// What the script says of its pads now, once it has begun.
    fn scripted(&self) -> Option<Vec<(PadId, PadReading)>> {
        let begun = self.script.iter().filter(|step| step.frame <= self.frame);
        let mut pads = std::collections::BTreeMap::new();
        for step in begun {
            pads.insert(step.pad.number(), (step.pad, step.reading));
        }
        (!pads.is_empty()).then(|| {
            pads.into_values()
                .filter(|(_, reading)| reading.connected)
                .collect()
        })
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

fn load(path: &std::path::Path) -> Result<Vec<Scripted>, String> {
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
            Ok(Scripted {
                frame: step.frame,
                pad: PadId::new(step.pad),
                reading,
            })
        })
        .collect()
}

impl PadRoute for MacPad {
    fn read(&mut self) -> Vec<(PadId, PadReading)> {
        self.frame += 1;
        let pads = self.scripted().unwrap_or_else(|| {
            let read = self.device.as_mut().map(thrum_app::gamepad::Gamepads::read);
            let read = read.unwrap_or_default().into_iter();
            read.map(|(id, device)| {
                let reading = PadReading {
                    connected: true,
                    buttons: device.buttons,
                    axes: device.axes,
                };
                (PadId::new(id), reading)
            })
            .collect()
        });
        if self.trace.is_some() {
            let last = std::mem::replace(&mut self.last, pads.clone());
            for (id, reading) in &pads {
                if !last.contains(&(*id, *reading)) {
                    self.record(&row(self.frame, *id, *reading));
                }
            }
            for (id, _) in last {
                if !pads.iter().any(|(here, _)| *here == id) {
                    self.record(&row(self.frame, id, PadReading::default()));
                }
            }
        }
        pads
    }

    fn rumble(&mut self, pad: PadId, pulse: RumblePulse) {
        let scripted = self.scripted().is_some();
        let device = self.device.as_mut().filter(|_| !scripted);
        let played =
            device.is_some_and(|pads| pads.rumble(pad.number(), pulse.strength, pulse.seconds));
        let row = serde_json::json!({
            "frame": self.frame,
            "pad": pad.number(),
            "rumble": { "strength": pulse.strength, "seconds": pulse.seconds },
            "sink": if scripted { "script" } else { "device" },
            "played": played,
        });
        self.record(&row);
    }
}

fn row(frame: u64, pad: PadId, reading: PadReading) -> serde_json::Value {
    serde_json::json!({
        "frame": frame,
        "pad": pad.number(),
        "connected": reading.connected,
        "buttons": crate::frame::pad::BUTTONS
            .iter()
            .enumerate()
            .filter(|(index, _)| reading.held(*index))
            .map(|(_, pad)| pad.name())
            .collect::<Vec<_>>(),
        "axes": reading.axes,
    })
}
