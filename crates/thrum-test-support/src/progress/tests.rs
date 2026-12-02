use std::process::{Command, Stdio};

use super::*;

const OPERATION: &str = "controlled submitted image";
const IDENTITY: &str = "frame 42, tick 7, generation 3";

#[test]
fn gpu_progress_under_controlled_delay_child() {
    let Ok(scenario) = std::env::var("THRUM_PROGRESS_CHILD") else {
        return;
    };
    let guard = Pending::start(OPERATION, "frame 42, tick 7", Timer::Controlled);
    guard.observe(IDENTITY);
    let timer = guard.signal.clone();
    let (producer, images) = mpsc::channel::<Result<(u64, [u8; 4]), &'static str>>();
    let mut first = true;
    let result = guard.wait(|_| {
        if std::mem::take(&mut first) {
            assert!(matches!(images.try_recv(), Err(mpsc::TryRecvError::Empty)));
            let (seen, acknowledgment) = mpsc::sync_channel(0);
            // Put the pending wait beyond its old ten-second limit.
            timer
                .send(Signal::AdvanceTo(Duration::from_secs(11), seen))
                .unwrap();
            acknowledgment.recv().unwrap();
            return Ok(None);
        }
        match scenario.as_str() {
            "delivered" => producer.send(Ok((42, [12, 34, 56, 255]))).unwrap(),
            "error" => producer.send(Err("original capture failed")).unwrap(),
            "silent" => {
                let (seen, _acknowledgment) = mpsc::sync_channel(0);
                timer.send(Signal::AdvanceTo(HANG_ALLOWANCE, seen)).unwrap();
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
    let (seen, _) = mpsc::sync_channel(0);
    assert!(
        timer.send(Signal::AdvanceTo(HANG_ALLOWANCE, seen)).is_err(),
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
