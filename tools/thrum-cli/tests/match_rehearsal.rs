use std::{path::Path, process::Command};

#[expect(
    clippy::print_stdout,
    reason = "nextest records the target case's measured evidence"
)]
pub(crate) fn rehearsal(exact: &str, witness: &str) {
    let executable = std::env::var_os("THRUM_SDK_MATCH_DEV_FIXTURE").unwrap_or_else(|| {
        let output = Command::new("python3")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/build_sdk_match_dev_fixture.py"))
            .output()
            .expect("build the feature-isolated SDK rehearsal");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .expect("fixture runner returns a UTF-8 executable path")
            .trim()
            .into()
    });
    let output = Command::new(executable)
        .args(["--exact", exact, "--nocapture"])
        .output()
        .expect("run the SDK SESSION rehearsal");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed; 0 failed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(stdout.contains(witness), "{stdout}");
    println!("{stdout}");
}
