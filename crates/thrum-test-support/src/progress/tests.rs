use std::process::{Command, Stdio};

use super::*;

const OPERATION: &str = "controlled submitted image";
const IDENTITY: &str = "frame 42, tick 7, generation 3";

#[test]
fn gpu_progress_under_controlled_delay_child() {
    let Ok(scenario) = std::env::var("THRUM_PROGRESS_CHILD") else {
        return;
    };
    let (timer, advances) = mpsc::channel::<(Duration, mpsc::Sender<()>)>();
    let guard = Pending::start(OPERATION, "frame 42, tick 7", move |disarm| {
        loop {
            if !matches!(disarm.try_recv(), Err(mpsc::TryRecvError::Empty)) {
                return false;
            }
            match advances.recv_timeout(super::super::wait::INTERVAL) {
                Ok((elapsed, _)) if elapsed >= HANG_ALLOWANCE => return true,
                Ok((_, observed)) => {
                    let _ = observed.send(());
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return false,
            }
        }
    });
    if scenario == "silent" {
        // A publication can remain pending even though intervening frames finish.
        for frame in [40, 41] {
            guard.observe(format_args!("intermediate frame {frame}, tick 6"));
            let (retired, image) = guard
                .pair_within(
                    &mut (),
                    |()| Ok::<_, std::convert::Infallible>(Some(frame)),
                    |()| Ok(Some([12, 34, 56, 255])),
                )
                .expect("intermediate frame");
            assert_eq!((retired, image), (frame, [12, 34, 56, 255]));
        }
    }
    guard.observe(IDENTITY);
    let (producer, images) = mpsc::channel::<Result<(u64, [u8; 4]), &'static str>>();
    let mut first = true;
    let result = guard.wait(|_| {
        if std::mem::take(&mut first) {
            assert!(matches!(images.try_recv(), Err(mpsc::TryRecvError::Empty)));
            let (seen, acknowledgment) = mpsc::channel();
            // Put the pending wait beyond its old ten-second limit.
            timer.send((Duration::from_secs(11), seen)).unwrap();
            acknowledgment.recv().unwrap();
            return Ok(None);
        }
        match scenario.as_str() {
            "delivered" => producer.send(Ok((42, [12, 34, 56, 255]))).unwrap(),
            "error" => producer.send(Err("original capture failed")).unwrap(),
            "silent" => {
                let (seen, _acknowledgment) = mpsc::channel();
                timer.send((HANG_ALLOWANCE, seen)).unwrap();
                // Model even a blocked poll. Keep the producer connected until the watchdog exits.
                std::hint::black_box(&producer);
            }
            _ => panic!("unknown child scenario"),
        }
        images.recv().expect("producer still connected").map(Some)
    });
    match scenario.as_str() {
        "delivered" => assert_eq!(result, Ok((42, [12, 34, 56, 255]))),
        "error" => assert_eq!(result, Err("original capture failed")),
        _ => panic!("the silent producer cannot return"),
    }
    let (seen, _) = mpsc::channel();
    assert!(
        timer.send((HANG_ALLOWANCE, seen)).is_err(),
        "delivery or an explicit error disarms and joins the watchdog"
    );
}

#[test]
fn gpu_progress_under_controlled_delay() {
    for scenario in ["delivered", "error", "silent"] {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "progress::tests::gpu_progress_under_controlled_delay_child",
            ])
            .env("THRUM_PROGRESS_CHILD", scenario)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("plain libtest child with normal output capture");
        let started = Instant::now();
        while child.try_wait().expect("child status").is_none() {
            if started.elapsed() >= Duration::from_secs(6) {
                drop(child.kill());
                let output = child
                    .wait_with_output()
                    .expect("reap stalled libtest child");
                panic!(
                    "{scenario}: hit the independent outer limit: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            thread::sleep(super::super::wait::INTERVAL);
        }
        let output = child.wait_with_output().expect("record child result");
        let stderr = String::from_utf8_lossy(&output.stderr);
        writeln!(
            std::io::stderr(),
            "{scenario}: status={}, elapsed={:?}\n{stderr}",
            output.status,
            started.elapsed()
        )
        .expect("child proof");
        assert!(stderr.contains(&format!("thrum-test-pending: {OPERATION}: {IDENTITY}")));
        if scenario == "silent" {
            for frame in [40, 41] {
                assert!(stderr.contains(&format!(
                    "thrum-test-pending: {OPERATION}: intermediate frame {frame}, tick 6"
                )));
            }
            assert_eq!(output.status.code(), Some(1));
            assert!(stderr.contains(&format!("thrum-test-hang: {OPERATION}: {IDENTITY}")));
        } else {
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stdout)
            );
            assert!(!stderr.contains("thrum-test-hang:"));
        }
    }
}

#[test]
fn gpu_progress_under_controlled_delay_pairs_either_arrival_order() {
    for retirement_first in [true, false] {
        let mut polls = 0;
        let result = Pending::new("one submitted frame", "frame 42").pair(
            &mut polls,
            |polls| {
                *polls += 1;
                Ok::<_, std::convert::Infallible>(
                    (*polls == if retirement_first { 1 } else { 3 }).then_some(42),
                )
            },
            |polls| {
                Ok((*polls == if retirement_first { 3 } else { 1 }).then_some([12, 34, 56, 255]))
            },
        );
        assert_eq!(result, Ok((42, [12, 34, 56, 255])));
        assert_eq!(polls, 3);
    }
}
