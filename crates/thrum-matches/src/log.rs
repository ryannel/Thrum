use std::{
    collections::VecDeque,
    io::{self, Write},
    sync::{
        Arc, Condvar, Mutex,
        mpsc::{self, Receiver},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

const REQUEST_ROWS: usize = 4096;
const BACKLOG_BYTES: usize = 4 * 1024 * 1024;
const MAX_SPARE: usize = 64 * 1024;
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
    assembling: usize,
    requests: usize,
    lost: u64,
    closed: bool,
}

impl Queue {
    fn available(&self) -> usize {
        BACKLOG_BYTES - self.bytes - self.assembling
    }

    fn enqueue(&mut self, row: Row) {
        self.bytes += row.cost();
        self.requests += usize::from(row.request);
        self.rows.push_back(row);
    }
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
        let mut queue = self.queue.lock().expect("log queue");
        *queue = Queue {
            closed: true,
            assembling: queue.assembling,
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

    pub(crate) fn host<'a>(&'a self, prefix: &'a [u8]) -> HostRow<'a> {
        HostRow {
            shared: &self.0,
            prefix,
            bytes: Some(Vec::new()),
            reserved: 0,
        }
    }

    pub(crate) fn request(&self, line: String) {
        self.push(line.into_bytes(), true);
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
        if row.cost() > queue.available() || (request && queue.requests >= REQUEST_ROWS) {
            queue.lost = queue.lost.saturating_add(1);
            return;
        }
        queue.enqueue(row);
        self.0.ready.notify_one();
    }
}

/// A line being assembled from a host pipe. It shares the backlog budget
/// before completion, so a long line requires no uncharged per-host buffer.
pub(crate) struct HostRow<'a> {
    shared: &'a Shared,
    prefix: &'a [u8],
    bytes: Option<Vec<u8>>,
    reserved: usize,
}

impl HostRow<'_> {
    pub(crate) fn append(&mut self, part: &[u8]) {
        let Some(bytes) = &mut self.bytes else { return };
        let empty = self.reserved == 0;
        let needed = if empty {
            self.prefix.len()
        } else {
            bytes.len()
        } + part.len()
            + 1;
        if needed > bytes.capacity() {
            let mut queue = self.shared.queue.lock().expect("log queue");
            let room = (self.reserved + queue.available()).saturating_sub(size_of::<Row>());
            if queue.closed || needed > room {
                if !queue.closed {
                    queue.lost = queue.lost.saturating_add(1);
                }
                self.bytes = None;
                queue.assembling -= std::mem::take(&mut self.reserved);
                return;
            }
            // Grow geometrically, but try the exact size rather than dropping
            // when only the speculative spare capacity would exceed the budget.
            let capacity = needed.max((bytes.capacity() * 2).min(needed + MAX_SPARE).min(room));
            bytes.reserve_exact(capacity - bytes.len());
            queue.assembling -= self.reserved;
            self.reserved = bytes.capacity() + size_of::<Row>();
            queue.assembling += self.reserved;
        }
        if empty {
            bytes.extend_from_slice(self.prefix);
        }
        bytes.extend_from_slice(part);
    }

    pub(crate) fn body(&self) -> Option<&[u8]> {
        self.bytes.as_deref()?.get(self.prefix.len()..)
    }

    pub(crate) fn enqueue(mut self) {
        if self.reserved == 0 {
            return;
        }
        let Some(mut bytes) = self.bytes.take() else {
            return;
        };
        bytes.push(b'\n');
        bytes.shrink_to_fit();
        let mut queue = self.shared.queue.lock().expect("log queue");
        queue.assembling -= std::mem::take(&mut self.reserved);
        if !queue.closed {
            queue.enqueue(Row {
                bytes,
                request: false,
            });
            self.shared.ready.notify_one();
        }
    }
}

impl Drop for HostRow<'_> {
    fn drop(&mut self) {
        if self.reserved != 0 {
            drop(self.bytes.take());
            self.shared.queue.lock().expect("log queue").assembling -= self.reserved;
        }
    }
}

impl Drop for Log {
    fn drop(&mut self) {
        self.0.queue.lock().expect("log queue").closed = true;
        self.0.ready.notify_one();
    }
}

impl LogWriter {
    pub(crate) fn finish(self, stopping: Duration, clock: &dyn Fn() -> Duration) {
        let deadline = stopping.saturating_add(STOP_WINDOW);
        loop {
            let left = deadline.saturating_sub(clock());
            if left.is_zero() {
                // The writer may still be in the kernel. Release its backlog now,
                // leaving only its single bounded in-flight row until output unblocks.
                self.shared.discard();
                return;
            }
            // Wake periodically to observe an advancing service clock. A quiet
            // interval is never a reason to abandon a blocked destination.
            match self.done.recv_timeout(left.min(Duration::from_millis(500))) {
                Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    drop(self.thread.join());
                    return;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
