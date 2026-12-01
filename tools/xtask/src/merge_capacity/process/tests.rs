use super::*;
use std::{
    os::unix::process::CommandExt,
    process::Command,
    thread,
    time::{Duration, Instant},
};

fn wait_for_exit(child: &ChildGroup) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !child.exited().expect("waitid") {
        assert!(Instant::now() < deadline, "leader did not exit");
        thread::yield_now();
    }
}

#[test]
fn merge_test_capacity_recovers_real_darwin_zombie_group_permission_error() {
    for expected in [0, 7] {
        let child = Command::new("/bin/sh")
            .args(["-c", &format!("exit {expected}")])
            .process_group(0)
            .spawn()
            .expect("spawn exiting leader");
        let mut child = ChildGroup::new(child).expect("group");
        // Model the stale running observation at the deadline by letting the
        // leader exit before the signal, while preserving its waitable status.
        wait_for_exit(&child);
        let status = child
            .stop_with("exited-case", |group| {
                let error = signal_group(group).expect_err("Darwin zombie group denies signal");
                assert_eq!(error.raw_os_error(), Some(libc::EPERM));
                Err(error)
            })
            .expect("recover the observed child status");
        assert_eq!(status.code(), Some(expected));
    }
}

#[test]
fn merge_test_capacity_does_not_mask_permission_denied_while_work_is_live() {
    let child = Command::new("/bin/sleep")
        .arg("30")
        .process_group(0)
        .spawn()
        .expect("spawn live child");
    let mut child = ChildGroup::new(child).expect("group");
    let error = child
        .stop_with("water-scene::plunge_gpu plunge", |_| {
            Err(io::Error::from_raw_os_error(libc::EPERM))
        })
        .expect_err("genuine permission denial fails");
    child.stop("cleanup").expect("stop fixture");
    assert_eq!(
        error.to_string(),
        "water-scene::plunge_gpu plunge: killpg(SIGKILL): Operation not permitted (os error 1)"
    );
}

#[test]
fn merge_test_capacity_rejects_permission_denial_with_an_exited_leader_and_live_descendant() {
    let child = Command::new("/bin/sh")
        .args(["-c", "/bin/sleep 30 &"])
        .process_group(0)
        .spawn()
        .expect("spawn descendant");
    let mut child = ChildGroup::new(child).expect("group");
    wait_for_exit(&child);
    let result = child.stop_with("descendant-case", |_| {
        Err(io::Error::from_raw_os_error(libc::EPERM))
    });
    let _ = child.stop("cleanup").expect("stop remaining descendant");
    assert_eq!(
        result
            .expect_err("the group still has live work")
            .to_string(),
        "descendant-case: killpg(SIGKILL): Operation not permitted (os error 1)"
    );
}
