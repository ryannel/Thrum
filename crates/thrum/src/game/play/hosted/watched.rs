//! The file a run keeps for a test of its window: its process, device and pictures, and the pointer.
use std::{
    fs::File,
    io::{Result, Write},
    path::Path,
};

use thrum_render::capabilities::DeviceCapabilities;

/// A run whose window a test watches.
pub(super) struct Watched {
    file: File,
    /// Presses of Tab still to make, which take the pointer and give it back.
    taps: u8,
}

/// The same file, as the running world writes to it.
pub(super) struct Record(File);

impl Watched {
    pub(super) fn begin(path: &Path, prove_pointer: bool) -> Result<Self> {
        let mut file = File::create(path)?;
        writeln!(file, "pid {}", std::process::id())?;
        let taps = if prove_pointer { 2 } else { 0 };
        Ok(Self { file, taps })
    }

    pub(super) fn record(&self) -> Result<Record> {
        self.file.try_clone().map(Record)
    }

    /// Note that the window took the pointer or let it go. It is true when Tab is to be pressed now.
    pub(super) fn pointer(&mut self, captured: bool, asked: bool) -> bool {
        drop(writeln!(self.file, "pointer {captured}"));
        // Advance from the window's acknowledgement of a requested grab or release.
        // A release caused by loss of focus must not advance the proof.
        let taps = captured == asked && matches!((self.taps, captured), (2, true) | (1, false));
        if taps {
            self.taps -= 1;
            drop(writeln!(self.file, "input Tab"));
        }
        taps
    }
}

impl Record {
    pub(super) fn device(&self, capabilities: &DeviceCapabilities) -> Result<()> {
        let admitted: Vec<_> = capabilities
            .hardware()
            .iter()
            .filter(|selection| selection.declined.is_none())
            .map(|selection| selection.request.feature.name())
            .collect();
        let record = serde_json::json!({
            "generation": capabilities.generation(),
            "adapter": capabilities.adapter().name,
            "backend": format!("{:?}", capabilities.adapter().backend),
            "admitted": admitted,
        });
        writeln!(&self.0, "capabilities {record}")
    }

    pub(super) fn picture(&self, shown: &serde_json::Value) {
        drop(writeln!(&self.0, "picture {shown}"));
    }
}
