//! Plain executable used on the Mac and through simctl spawn.

use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let output = match arguments.next().as_deref() {
        None | Some("vectors") => nav_run::vector_rows(),
        Some("cells") => {
            let divisions = arguments
                .map(|word| word.parse::<i32>())
                .collect::<Result<Vec<_>, _>>()?;
            serde_json::to_string_pretty(&nav_run::cells(&divisions))? + "\n"
        }
        Some("trek") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None | Some("rewind") => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown trek mode {mode}").into()),
            };
            match (arguments.next().as_deref(), arguments.next()) {
                (None, _) => nav_run::trek(straight, parallel) + "\n",
                (Some("--store"), Some(root)) => {
                    nav_run::trek_stored(straight, parallel, std::path::Path::new(&root))? + "\n"
                }
                _ => return Err("trek takes a mode and optionally --store <store root>".into()),
            }
        }
        Some("store-pack") => {
            let root = arguments.next().ok_or("store-pack takes a store root")?;
            nav_run::pack(std::path::Path::new(&root))? + "\n"
        }
        #[cfg(target_os = "macos")]
        Some("cook-trek") => {
            let root = arguments.next().ok_or("cook-trek takes a folder")?;
            nav_run::cook_trek(std::path::Path::new(&root))? + "\n"
        }
        Some("route-trek") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None | Some("rewind") => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown route trek mode {mode}").into()),
            };
            nav_run::route_trek(straight, parallel) + "\n"
        }
        Some("link-trek") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None | Some("rewind") => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown link trek mode {mode}").into()),
            };
            nav_run::link_trek(straight, parallel) + "\n"
        }
        Some(command) => return Err(format!("unknown runner command {command}").into()),
    };
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}
