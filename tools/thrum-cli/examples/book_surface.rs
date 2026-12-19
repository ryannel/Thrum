//! For the book's guard: print the tool's surface, and why it refuses each command line read
//! from standard input as a JSON array of argument arrays (each without the leading `thrum`).

use std::io::{Read, Write};

fn main() {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .expect("read the command lines");
    let lines: Vec<Vec<String>> = if input.trim().is_empty() {
        Vec::new()
    } else {
        serde_json::from_str(&input).expect("a JSON array of argument arrays")
    };
    let refusals: Vec<_> = lines.into_iter().map(thrum_cli::command_refusal).collect();
    let mut surface = thrum_cli::surface();
    surface["refusals"] = serde_json::json!(refusals);
    writeln!(std::io::stdout(), "{surface}").expect("write the surface");
}
