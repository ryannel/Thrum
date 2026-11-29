//! Plain executable used on the Mac and through simctl spawn.

use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let output = match arguments.next().as_deref() {
        None | Some("vectors") => sim3d_run::vector_rows(),
        Some("walk") => {
            let mode = arguments.next();
            let (straight, parallel) = match mode.as_deref() {
                None => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown walk mode {mode}").into()),
            };
            sim3d_run::walk(straight, parallel) + "\n"
        }
        Some(command) => return Err(format!("unknown runner command {command}").into()),
    };
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}
