//! The installed Thrum authoring tool.

fn main() -> std::process::ExitCode {
    thrum_cli::entry(
        std::env::args().skip(1),
        None,
        &thrum_cli::ProcessEnvironment::from_vars(std::env::vars_os()),
    )
}
