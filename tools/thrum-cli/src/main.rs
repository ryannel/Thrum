//! The installed Thrum authoring tool.

fn main() -> std::process::ExitCode {
    thrum_cli::entry(std::env::args().skip(1), None)
}
