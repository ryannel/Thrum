use std::{
    collections::VecDeque,
    io::{self, Write},
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{self, Receiver},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const REQUEST_ROWS: usize = 4096;
const BACKLOG_BYTES: usize = 4 * 1024 * 1024;
const STOP_WINDOW: Duration = Duration::from_millis(9750);

struct Row {
    bytes: Vec<u8>,
    request: bool,
}

impl Row {
    fn cost(&self) -> usize {
        self.bytes.capacity() + size_of::<Self>()
    }
}

#[derive(Default)]
struct Queue {
    rows: VecDeque<Row>,
    bytes: usize,
    requests: usize,
    lost: u64,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}

impl Shared {
    fn next(&self) -> (Option<Row>, u64) {
        let queue = self.queue.lock().expect("log queue");
        let mut queue = self
            .ready
            .wait_while(queue, |q| q.rows.is_empty() && !q.closed)
            .expect("log queue");
        let row = queue.rows.pop_front();
        if let Some(row) = &row {
            queue.bytes -= row.cost();
            queue.requests -= usize::from(row.request);
        }
        (row, std::mem::take(&mut queue.lost))
    }

    fn discard(&self) {
        *self.queue.lock().expect("log queue") = Queue {
            closed: true,
            ..Queue::default()
        };
        self.ready.notify_one();
    }
}

pub(crate) struct Log(Arc<Shared>);

pub(crate) struct LogWriter {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
    done: Receiver<()>,
}

impl Log {
    pub(crate) fn open() -> (Self, LogWriter) {
        let out = io::stdout();
        Self::with_sink(move |bytes| out.lock().write_all(bytes))
    }

    fn with_sink(
        mut write: impl FnMut(&[u8]) -> io::Result<()> + Send + 'static,
    ) -> (Self, LogWriter) {
        let shared = Arc::new(Shared::default());
        let worker = Arc::clone(&shared);
        let (finished, done) = mpsc::channel();
        let thread = thread::spawn(move || {
            loop {
                let (row, lost) = worker.next();
                if lost != 0 && write(format!("log dropped {lost} rows\n").as_bytes()).is_err() {
                    break;
                }
                let Some(row) = row else { break };
                if write(&row.bytes).is_err() {
                    break;
                }
            }
            worker.discard();
            let _result = finished.send(());
        });
        (
            Self(Arc::clone(&shared)),
            LogWriter {
                shared,
                thread,
                done,
            },
        )
    }

    pub(crate) fn event(&self, line: String) {
        self.push(line.into_bytes(), false);
    }

    pub(crate) fn host(&self, port: u16, stream: &str, body: &[u8]) {
        let mut line = format!("host {port} {stream} ").into_bytes();
        line.reserve_exact(body.len() + 1);
        line.extend_from_slice(body);
        self.push(line, false);
    }

    pub(crate) fn request(&self, line: String) {
        self.push(line.into_bytes(), true);
    }

    pub(crate) fn dropped(&self) {
        let mut queue = self.0.queue.lock().expect("log queue");
        queue.lost = queue.lost.saturating_add(1);
    }

    fn push(&self, mut bytes: Vec<u8>, request: bool) {
        bytes.push(b'\n');
        let row = Row { bytes, request };
        let mut queue = self.0.queue.lock().expect("log queue");
        if queue.closed {
            return;
        }
        // Never hold the sink or wait for space here. Preserve older admitted
        // rows in order and report loss when the sink can accept data again.
        if queue.bytes + row.cost() > BACKLOG_BYTES || (request && queue.requests >= REQUEST_ROWS) {
            queue.lost = queue.lost.saturating_add(1);
            return;
        }
        queue.bytes += row.cost();
        queue.requests += usize::from(request);
        queue.rows.push_back(row);
        self.0.ready.notify_one();
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        self.0.queue.lock().expect("log queue").closed = true;
        self.0.ready.notify_one();
    }
}

impl LogWriter {
    pub(crate) fn finish(self, stopping: Instant) {
        self.finish_by(stopping + STOP_WINDOW);
    }

    fn finish_by(self, deadline: Instant) {
        let left = deadline.saturating_duration_since(Instant::now());
        if self.done.recv_timeout(left) == Err(mpsc::RecvTimeoutError::Timeout) {
            // The writer may still be in the kernel. Release its backlog now,
            // leaving only its single bounded in-flight row until output unblocks.
            self.shared.discard();
        } else {
            drop(self.thread.join());
        }
    }
}

#[cfg(test)]
mod tests;
