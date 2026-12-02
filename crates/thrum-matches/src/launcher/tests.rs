use super::{Duration, Instant, Refusal, ReportLine};

#[test]
fn a_queued_report_uses_receipt_time_not_supervisor_time() {
    let tick = Duration::from_nanos(1);
    let early = Instant::now() + Duration::from_secs(1);
    let deadline = early + tick;
    let report = |arrived| ReportLine {
        arrived,
        bytes: b"{\"event\":\"host\",\"ticket\":\"ticket\",\"rule_set\":\"rules\"}\n".to_vec(),
    };
    assert_eq!(
        report(early)
            .before(deadline)
            .expect("timely report")
            .ticket,
        "ticket"
    );
    for late in [deadline, deadline + tick] {
        assert_eq!(
            report(late).before(deadline).err(),
            Some(Refusal::HostDidNotStart)
        );
    }
}
