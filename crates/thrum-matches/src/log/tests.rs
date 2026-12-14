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
            let prefix = format!("host {port} stdout ");
            let mut row = log.host(prefix.as_bytes());
            row.append(&payload);
            row.enqueue();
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
    blocked.recv().expect("writer entered the sink");
    log.event("queued".into());
    drop(log);
    let stopping = Duration::from_secs(7);
    let deadline = stopping + STOP_WINDOW;
    let reads = std::cell::Cell::new(0);
    writer.finish(stopping, &|| {
        let queue = shared.queue.lock().expect("log queue");
        assert_eq!(queue.rows.len(), 1);
        reads.set(reads.get() + 1);
        if reads.get() == 1 {
            deadline.saturating_sub(Duration::from_millis(1))
        } else {
            deadline
        }
    });
    assert_eq!(reads.get(), 2);
    {
        let queue = shared.queue.lock().expect("log queue");
        assert!(queue.rows.is_empty() && queue.bytes == 0 && queue.closed);
    }
    resume.send(()).expect("writer did not block shutdown");
}

#[test]
fn unfinished_host_lines_share_the_queue_budget_until_admitted_or_discarded() {
    let shared = Arc::new(Shared::default());
    let log = Log(Arc::clone(&shared));
    let chunk = [b'x'; 8192];
    let mut unfinished = log.host(b"first ");
    for _ in 0..384 {
        unfinished.append(&chunk);
    }
    assert_eq!(unfinished.body().expect("first partial").len(), 3 << 20);
    let mut second = log.host(b"second ");
    for _ in 0..160 {
        second.append(&chunk);
    }
    assert!(
        second.body().is_none(),
        "shared budget refuses the second row"
    );
    {
        let queue = shared.queue.lock().expect("log queue");
        assert!(queue.assembling <= BACKLOG_BYTES);
        assert!(queue.assembling >= 3 << 20);
        assert_eq!(queue.lost, 1, "one loss for the entire second row");
    }
    unfinished.enqueue();
    let (row, lost) = shared.next();
    assert_eq!(row.expect("admitted long row").bytes.len(), (3 << 20) + 7);
    assert_eq!(lost, 1);
    let queue = shared.queue.lock().expect("log queue");
    assert_eq!(queue.assembling + queue.bytes, 0);
}
