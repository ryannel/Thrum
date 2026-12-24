//! Plain executable used on the Mac and through `simctl spawn`.

use std::io::{self, Write};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let (command, scene) = (arguments.next(), arguments.next());
    if let (Some(command @ ("digests" | "costs")), Some(scene)) =
        (command.as_deref(), scene.as_deref())
    {
        let output = if command == "digests" {
            dynamics3d_run::run_scene_digests(scene)
        } else {
            dynamics3d_run::run_scene_costs(scene) + "\n"
        };
        io::stdout().lock().write_all(output.as_bytes())?;
        return Ok(());
    }
    let output = match command.as_deref() {
        None | Some("wp3-vectors") => dynamics3d_run::run_wp3_vectors(),
        Some("wp3-digests") => dynamics3d_run::run_wp3_digests(),
        Some("wp3-costs") => dynamics3d_run::run_wp3_costs() + "\n",
        Some("wp4-vectors") => dynamics3d_run::run_wp4_vectors(),
        Some("wp4-digests") => dynamics3d_run::run_wp4_digests(),
        Some("wp4-costs") => dynamics3d_run::run_wp4_costs() + "\n",
        Some("wp5-digests") => dynamics3d_run::run_wp5_digests(),
        Some("wp5-costs") => dynamics3d_run::run_wp5_costs() + "\n",
        Some(command) => return Err(format!("unknown dynamics3d-run command {command}").into()),
    };
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}
