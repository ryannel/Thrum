use std::{
    io::{self, Write},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const REQUEST_ROWS: usize = 4096;
const LOG_IDLE: Duration = Duration::from_millis(500);
const STOP_WINDOW: Duration = Duration::from_millis(9750);

struct Row {
    bytes: Vec<u8>,
    request: bool,
}

#[derive(Default)]
struct Counts {
    requests: AtomicUsize,
    written: AtomicUsize,
}

pub(crate) struct Log {
    rows: Sender<Row>,
    counts: Arc<Counts>,
}

pub(crate) struct LogWriter {
    thread: JoinHandle<()>,
    done: Receiver<()>,
    counts: Arc<Counts>,
}

impl Log {
    pub(crate) fn open() -> (Self, LogWriter) {
        let (send, rows) = mpsc::channel::<Row>();
        let (finished, done) = mpsc::channel();
        let counts = Arc::new(Counts::default());
        let worker_counts = Arc::clone(&counts);
        let thread = thread::spawn(move || {
            let out = io::stdout();
            for mut row in rows {
                if row.request {
                    worker_counts.requests.fetch_sub(1, Ordering::Relaxed);
                }
                row.bytes.push(b'\n');
                if out.lock().write_all(&row.bytes).is_err() {
                    // Closing the receiver makes subsequent sends discard their
                    // rows without holding a pipe reader or request worker.
                    break;
                }
                worker_counts.written.fetch_add(1, Ordering::Relaxed);
            }
            let _result = finished.send(());
        });
        (
            Self {
                rows: send,
                counts: Arc::clone(&counts),
            },
            LogWriter {
                thread,
                done,
                counts,
            },
        )
    }

    pub(crate) fn event(&self, line: String) {
        self.push(line.into_bytes(), false);
    }

    pub(crate) fn host(&self, port: u16, stream: &str, body: &[u8]) {
        let mut line = format!("host {port} {stream} ").into_bytes();
        line.extend_from_slice(body);
        self.push(line, false);
    }

    pub(crate) fn request(&self, line: String) {
        if self
            .counts
            .requests
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
                (count < REQUEST_ROWS).then_some(count + 1)
            })
            .is_ok()
        {
            self.push(line.into_bytes(), true);
        }
    }

    fn push(&self, bytes: Vec<u8>, request: bool) {
        // Host output is produced by the operator's configured program. Queue it
        // independently of the sink so a burst cannot block that host or lose rows.
        if self.rows.send(Row { bytes, request }).is_err() && request {
            self.counts.requests.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

impl LogWriter {
    pub(crate) fn finish(self, stopping: Instant) {
        let deadline = stopping + STOP_WINDOW;
        loop {
            let before = self.counts.written.load(Ordering::Relaxed);
            let left = deadline.saturating_duration_since(Instant::now());
            match self.done.recv_timeout(left.min(LOG_IDLE)) {
                Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    drop(self.thread.join());
                    return;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if left <= LOG_IDLE || self.counts.written.load(Ordering::Relaxed) == before {
                // A sink with no reader must not hold service shutdown open.
                return;
            }
        }
    }
}
