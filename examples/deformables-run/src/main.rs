//! Plain executable used on the Mac and through `simctl spawn`.

use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let output = match (arguments.next().as_deref(), arguments.next()) {
        (None | Some("run"), None) => deformables_run::digests(),
        (Some("costs"), Some(person)) => deformables_run::costs(&std::fs::read(person)?) + "\n",
        _ => return Err("deformables-run [run | costs <person>]".into()),
    };
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}
