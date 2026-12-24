//! The installed Thrum authoring tool.

fn main() -> std::process::ExitCode {
    // The engine's own build runs this program in place of the compiler.
    if let Some(done) = thrum_cli::compile_one() {
        return done;
    }
    thrum_cli::entry(
        std::env::args().skip(1),
        None,
        &thrum_cli::ProcessEnvironment::from_vars(std::env::vars_os()),
    )
}
