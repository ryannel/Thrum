use std::{
    fs::{self, File},
    io::{BufWriter, Write as _},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use thrum_test_support::Scratch;

pub(super) fn check_game(source: &str) -> Output {
    compile_fixture(source, &["--crate-name", "linked_game", "--emit=metadata"])
}

pub(super) fn build_game(source: &str) -> Output {
    compile_fixture(source, &["--crate-name", "linked_game"])
}

pub(super) fn compile_fixture(source: &str, options: &[&str]) -> Output {
    let (sdk_directory, dependencies) = compiler_dependencies();
    let sdk = sdk_library(&sdk_directory, &dependencies);
    let scratch = Scratch::new("sdk-compile");
    let arguments = scratch.join("dependencies.args");
    let mut response =
        BufWriter::new(File::create(&arguments).expect("create rustc response file"));
    for dependency in dependencies {
        // Default rustc response files accept one literal argument per line, including spaces.
        writeln!(response, "-Ldependency={}", dependency.display()).expect("write dependency path");
    }
    response.flush().expect("finish rustc response file");

    let mut response_argument = std::ffi::OsString::from("@");
    response_argument.push(&arguments);
    let mut child = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .arg("--edition=2024")
        .args(options)
        .arg(response_argument)
        .arg("--extern")
        .arg(format!("thrum={}", sdk.display()))
        .arg("-o")
        .arg(scratch.join("game"))
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("run rustc for the SDK fixture");
    child
        .stdin
        .take()
        .expect("rustc input")
        .write_all(source.as_bytes())
        .expect("send fixture source");
    child.wait_with_output().expect("collect compiler output")
}

fn compiler_dependencies() -> (PathBuf, Vec<PathBuf>) {
    let binary = std::env::current_exe().expect("locate the integration test");
    let directory = binary
        .parent()
        .expect("the integration test is in a build directory");
    if directory.file_name().is_some_and(|name| name == "out") {
        // The merge runner's Cargo puts each unit in build/<package>/<unit>/out.
        let build = directory
            .ancestors()
            .nth(3)
            .expect("Cargo's build directory");
        let dependencies = children(build)
            .flat_map(|package| children(&package))
            .map(|unit| unit.join("out"))
            .filter(|out| out.is_dir())
            .collect();
        (build.join("thrum-named"), dependencies)
    } else {
        // A package-only Cargo test may keep every linked unit in deps/.
        (directory.to_path_buf(), vec![directory.to_path_buf()])
    }
}

fn children(directory: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
}

/// The engine under the name a game gives it, which the compiler then uses in what it says.
fn sdk_library(directory: &Path, dependencies: &[PathBuf]) -> PathBuf {
    dependencies
        .iter()
        .filter(|path| path.starts_with(directory))
        .flat_map(|path| children(path))
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("libthrum-"))
                && path.extension().is_some_and(|ext| ext == "rlib")
        })
        .max_by_key(|path| {
            path.metadata()
                .and_then(|metadata| metadata.modified())
                .ok()
        })
        .expect("Cargo linked the SDK library into this test")
}
