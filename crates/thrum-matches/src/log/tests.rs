use super::*;

#[test]
fn paused_sink_keeps_a_bounded_backlog_across_host_lifetimes() {
    // No writer drains this queue. Simulate successive hosts that report and
    // retire even while enough output arrives to exceed the buffer many times.
    let shared = Arc::new(Shared::default());
    let log = Log(Arc::clone(&shared));
    let payload = vec![b'x'; 65_536];
    for port in 1..=4 {
        for _ in 0..128 {
            log.host(port, "stdout", &payload);
        }
    }
    {
        let queue = shared.queue.lock().expect("log queue");
        assert!(queue.bytes <= BACKLOG_BYTES);
        assert!(queue.bytes > BACKLOG_BYTES - payload.len() - 128);
        assert!(queue.lost > 0);
        assert_eq!(queue.rows.len() as u64 + queue.lost, 512);
    }
    let (row, lost) = shared.next();
    assert!(
        row.expect("oldest accepted row")
            .bytes
            .starts_with(b"host 1 ")
    );
    assert!(lost > 0);
    shared.discard();
    let queue = shared.queue.lock().expect("log queue");
    assert!(queue.rows.is_empty() && queue.bytes == 0 && queue.closed);
}

#[test]
fn shutdown_discards_queued_data_if_the_sink_never_responds() {
    let (entered, blocked) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    let (log, writer) = Log::with_sink(move |_| {
        entered.send(()).expect("one in-flight row");
        wait.recv().expect("unblock writer after the deadline");
        Ok(())
    });
    let shared = Arc::clone(&writer.shared);
    log.event("in flight".into());
    blocked
        .recv_timeout(Duration::from_secs(2))
        .expect("writer entered the sink");
    log.event("queued".into());
    drop(log);
    writer.finish_by(Instant::now());
    {
        let queue = shared.queue.lock().expect("log queue");
        assert!(queue.rows.is_empty() && queue.bytes == 0 && queue.closed);
    }
    resume.send(()).expect("writer did not block shutdown");
}
