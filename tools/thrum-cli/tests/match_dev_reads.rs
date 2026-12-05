use std::{path::Path, process::Command};

const REHEARSAL: &str = "game::multiplayer::tests::dev_reads::live_match_worlds_expose_committed_dev_reads_without_accepting_writes";

#[test]
fn committed_match_reads_rehearsal() {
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
        String::from_utf8(output.stdout).unwrap().trim().into()
    });
    let output = Command::new(executable)
        .args(["--exact", REHEARSAL, "--nocapture"])
        .output()
        .expect("run the SDK match with its real dev links");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed; 0 failed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains("host and guest confirmed digest"),
        "{stdout}"
    );
    println!("{stdout}");
}
