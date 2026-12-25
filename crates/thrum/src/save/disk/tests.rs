use std::path::Path;

use thrum_test_support::Scratch;

use super::{Disk, free_name, put_back, replace};
use crate::save::Aside;

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).expect("test fixture")
}

#[test]
fn the_last_bytes_given_win_and_are_read_back_at_once() {
    let folder = Scratch::new("last-write");
    let path = folder.join("deep/best.save");
    let disk = Disk::default();
    assert_eq!(disk.read(&path, 9).unwrap(), None);
    for count in 0..200 {
        disk.write(path.clone(), count.to_string().into_bytes());
        assert_eq!(
            disk.read(&path, 9).unwrap(),
            Some(count.to_string().into_bytes())
        );
    }
    assert!(disk.completed().len() < 200);
    drop(disk);
    assert_eq!(text(&path), "199");
    assert_eq!(std::fs::read_dir(folder.join("deep")).unwrap().count(), 1);
    assert!(Disk::default().read(&path, 2).is_err());
}

#[test]
fn a_kept_file_never_takes_the_name_of_another() {
    let folder = Scratch::new("kept-names");
    let path = folder.join("best.save");
    let disk = Disk::default();
    for (round, name) in [
        (0, "best.unreadable.save"),
        (1, "best.unreadable-2.save"),
        (2, "best.unreadable-3.save"),
    ] {
        std::fs::write(&path, round.to_string()).unwrap();
        let kept = disk.keep_aside(&path, Aside::Unreadable);
        assert_eq!(kept, folder.join(name));
        assert_eq!(disk.keep_aside(&path, Aside::Unreadable), kept);
        assert_eq!(text(&path), round.to_string(), "not moved before a write");
        disk.write(path.clone(), *b"new");
        while disk.completed().is_empty() {
            std::thread::yield_now();
        }
        // Only the first write after it moves it.
        disk.write(path.clone(), *b"newer");
        while disk.completed().is_empty() {
            std::thread::yield_now();
        }
        assert_eq!(text(&kept), round.to_string());
        assert_eq!(text(&path), "newer");
    }
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 4);
}

#[test]
fn a_write_that_fails_leaves_the_old_file_under_its_own_name() {
    let folder = Scratch::new("failed-write");
    let path = folder.join("best.save");
    std::fs::write(&path, "old").unwrap();
    // The new file cannot be made, as on a full disk.
    let next = folder.join(format!(".best.save-{}.tmp", std::process::id()));
    std::fs::create_dir(&next).unwrap();
    let aside = free_name(&path, "unreadable");
    replace(&path, b"new", Some(&aside)).unwrap_err();
    assert_eq!(text(&path), "old");
    assert!(!aside.exists());
    std::fs::remove_dir(&next).unwrap();
    replace(&path, b"new", Some(&aside)).unwrap();
    assert_eq!((text(&path), text(&aside)), ("new".into(), "old".into()));
}

#[test]
fn an_old_file_that_cannot_go_back_keeps_its_second_name() {
    let folder = Scratch::new("put-back");
    let (path, kept) = (folder.join("best.save"), folder.join("kept.save"));
    std::fs::write(&kept, "old").unwrap();
    put_back(&kept, &folder.join("gone/best.save"));
    assert_eq!(text(&kept), "old");
    // Linked, as `keep` leaves it, and moved, as on a volume without links.
    std::fs::hard_link(&kept, &path).unwrap();
    put_back(&kept, &path);
    assert_eq!((text(&path).as_str(), kept.exists()), ("old", false));
    std::fs::rename(&path, &kept).unwrap();
    put_back(&kept, &path);
    assert_eq!((text(&path).as_str(), kept.exists()), ("old", false));
}

/// A folder where the slot should be is as unreadable as a damaged file, and cannot be linked.
#[test]
fn whatever_holds_the_name_is_kept() {
    let folder = Scratch::new("folder-slot");
    let path = folder.join("best.save");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("inside"), "old").unwrap();
    let disk = Disk::default();
    disk.read(&path, 99).unwrap_err();
    let kept = disk.keep_aside(&path, Aside::Unreadable);
    disk.write(path.clone(), *b"new");
    drop(disk);
    assert_eq!(text(&path), "new");
    assert_eq!(text(&kept.join("inside")), "old");
}

/// Started by the next test in a process of its own, which ends without running a destructor.
#[test]
#[ignore = "the child of a_process_that_exits_waits_for_its_writes"]
fn exits_with_a_write_under_way() {
    let Some(path) = std::env::var_os("THRUM_TEST_EXIT_WRITE") else {
        return;
    };
    let disk = Disk::default();
    disk.write(path.into(), vec![7; 32 * 1024 * 1024]);
    std::process::exit(0);
}

#[test]
fn a_process_that_exits_waits_for_its_writes() {
    let folder = Scratch::new("exit-write");
    let path = folder.join("best.save");
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "--ignored",
            "save::disk::tests::exits_with_a_write_under_way",
        ])
        .env("THRUM_TEST_EXIT_WRITE", &path)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 32 * 1024 * 1024);
}
