use super::*;
use std::{
    io::{BufRead, BufReader},
    process::Stdio,
};

fn ticket(id: u128, run: &str, weight: usize, active: bool) -> Ticket {
    Ticket {
        id,
        run: run.to_owned(),
        weight,
        active,
    }
}

#[test]
fn merge_timeout_policy_reserves_capacity_for_the_exact_retry_until_it_finishes() {
    assert_eq!(admission_weight(1, false), 1);
    assert_eq!(admission_weight(CAPACITY, true), CAPACITY);
    let mut tickets: Vec<_> = (1..=13).map(|id| ticket(id, "a", 1, true)).collect();
    tickets.push(ticket(14, "b", admission_weight(1, true), false));
    tickets.push(ticket(15, "a", 1, false));
    assert_eq!(next_ticket(&tickets, CAPACITY), None);

    let retry = tickets
        .iter()
        .find(|ticket| ticket.id == 14)
        .expect("retry");
    assert_eq!(retry.weight, CAPACITY - 1);
    tickets.retain(|ticket| ticket.id == 1 || !ticket.active);
    assert_eq!(next_ticket(&tickets, CAPACITY), Some(14));
    tickets
        .iter_mut()
        .find(|ticket| ticket.id == 14)
        .expect("retry")
        .active = true;
    assert_eq!(next_ticket(&tickets, CAPACITY), None);

    tickets.retain(|ticket| ticket.id != 14);
    assert_eq!(next_ticket(&tickets, CAPACITY), Some(15));
}

#[test]
fn merge_test_capacity_reserves_released_slots_for_the_late_heavy_case() {
    let mut cases = vec![
        ticket(1, "a", 4, true),
        ticket(2, "a", 4, true),
        ticket(3, "a", 6, true),
        ticket(4, "a", 1, false),
        ticket(5, "b", 8, false),
        ticket(6, "b", 1, false),
    ];
    assert_eq!(next_ticket(&cases, 14), None);
    cases.remove(0);
    assert_eq!(next_ticket(&cases, 14), None);
    cases.remove(0);
    assert_eq!(next_ticket(&cases, 14), Some(5));
    cases
        .iter_mut()
        .find(|case| case.id == 5)
        .expect("B")
        .active = true;
    assert_eq!(next_ticket(&cases, 14), None);
    cases.retain(|case| case.run == "a");
    assert_eq!(next_ticket(&cases, 14), Some(4));
}

#[test]
fn merge_test_capacity_lease_survives_the_wrapper_until_the_worker_stops() {
    let path = std::env::temp_dir().join(format!(
        "thrum-capacity-{}-{}",
        std::process::id(),
        timestamp().expect("clock")
    ));
    let queue = Queue::open(path.clone()).expect("queue");
    let lease = queue.admit("a".into(), 8, parent_pid()).expect("admit A");
    let mut command = Command::new("/bin/sh");
    command
        .args(["-c", "/bin/sleep 30 & echo ready; wait"])
        .stdout(Stdio::piped())
        .process_group(0);
    inherit_lease(&mut command, lease.as_raw_fd());
    let mut worker = command.spawn().expect("launch worker");
    let mut stdout = BufReader::new(worker.stdout.take().expect("worker stdout"));
    let mut ready = String::new();
    stdout.read_line(&mut ready).expect("descendant started");
    assert_eq!(ready, "ready\n");
    drop(lease);
    queue.lock.lock().expect("lock");
    let active = queue.live_tickets().expect("active worker");
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].weight, 8);
    assert!(active[0].active);
    ChildGroup::new(worker)
        .expect("child group")
        .stop("worker")
        .expect("stop worker and descendant");
    assert_eq!(stdout.read_line(&mut ready).expect("descendant stopped"), 0);
    queue.lock.unlock().expect("unlock");
    let restored = queue.admit("b".into(), 14, parent_pid()).expect("admit B");
    drop(restored);
    fs::remove_dir_all(path).expect("remove fixture");
}

#[test]
fn merge_test_capacity_uses_execution_time_for_timeout_and_keeps_assertions_hard() {
    use crate::nextest::{first_pass_times, passes_after_reruns};

    let case = |result, elapsed, failure| {
        format!(
            "<testcase name=\"case\" classname=\"pkg\" time=\"14\">{failure}             <system-out>{FIRST_REPORT}{result} {elapsed} 8 1 5000000001 14000000001\n</system-out></testcase>"
        )
    };
    let pass = first_pass_times(&case("pass", 9_000_000_000_u64, ""), true).expect("pass report");
    assert_eq!(pass[0].seconds.to_bits(), 9.0_f64.to_bits());
    assert!(!pass[0].failed);
    let stopped = first_pass_times(
        &case(
            "timeout",
            10_000_000_000,
            "<failure type=\"test failure\"></failure>",
        ),
        true,
    )
    .expect("timeout report");
    assert!(stopped[0].failed && stopped[0].timed_out);
    let assertion = first_pass_times(
        &case(
            "failure",
            2_000_000_000,
            "<failure type=\"test failure\"></failure>",
        ),
        true,
    )
    .expect("assertion report");
    assert!(assertion[0].failed && !assertion[0].timed_out);
    assert!(!passes_after_reruns(&assertion, &[], true));
    assert!(first_pass_times(&case("pass", 10_000_000_001, ""), true).is_err());
    let missing = first_pass_times(
        r#"<testcase name="case" classname="pkg"><failure/>printed pass</testcase>"#,
        true,
    );
    assert_eq!(
        missing.err().expect("missing report fails").to_string(),
        "missing first-pass execution report for pkg case"
    );
}

#[test]
fn setup_scripts_do_not_require_a_test_wrapper_execution_report() {
    let report = r#"<testcase classname="@setup-script:sdk-dev-fixtures" name="sdk-dev-fixtures" time="30"/>"#;
    let times =
        crate::nextest::first_pass_times(report, true).expect("setup isn't a supervised test");
    assert_eq!(times.len(), 0);
}
