//! Plain executable used on the Mac and through simctl spawn.

use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let output = match arguments.next().as_deref() {
        None | Some("herd") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown herd mode {mode}").into()),
            };
            npc_run::herd(straight, parallel) + "\n"
        }
        Some("crowd") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown crowd mode {mode}").into()),
            };
            npc_run::crowd(straight, parallel) + "\n"
        }
        Some("bank") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown bank mode {mode}").into()),
            };
            npc_run::bank(straight, parallel) + "\n"
        }
        Some("visit") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown visit mode {mode}").into()),
            };
            npc_run::visit(straight, parallel) + "\n"
        }
        Some("errand") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown errand mode {mode}").into()),
            };
            npc_run::errand(straight, parallel) + "\n"
        }
        Some("watch") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown watch mode {mode}").into()),
            };
            npc_run::watch(straight, parallel) + "\n"
        }
        Some("chase") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown chase mode {mode}").into()),
            };
            npc_run::chase(straight, parallel) + "\n"
        }
        Some("range") => {
            let (straight, parallel) = match arguments.next().as_deref() {
                None => (false, false),
                Some("straight") => (true, false),
                Some("parallel") => (false, true),
                Some(mode) => return Err(format!("unknown range mode {mode}").into()),
            };
            npc_run::range(straight, parallel) + "\n"
        }
        Some("why") => {
            let character = arguments.next().map(|a| a.parse()).transpose()?;
            let tick = arguments.next().map(|a| a.parse()).transpose()?;
            npc_run::why(character, tick)
        }
        Some("why-visit") => {
            let character = arguments.next().map(|a| a.parse()).transpose()?;
            let tick = arguments.next().map(|a| a.parse()).transpose()?;
            npc_run::why_visit(character, tick)
        }
        Some("why-errand") => {
            let character = arguments.next().map(|a| a.parse()).transpose()?;
            let tick = arguments.next().map(|a| a.parse()).transpose()?;
            npc_run::why_errand(character, tick)
        }
        Some(command) => return Err(format!("unknown runner command {command}").into()),
    };
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}
