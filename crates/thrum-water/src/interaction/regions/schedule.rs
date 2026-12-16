//! Cooperative window preparation shared by native and WebGPU.
//!
//! A pending map is immutable. Its flood, carriage fit and two shore
//! sweeps can suspend between rows, including in the middle of a large
//! connected component. Only submitted steps advance the schedule.
use super::{Arc, CELLS, DEPTHS, Map, SIDE, WetHollows, Window};
use std::future::{Future, poll_fn};
use std::pin::Pin;
use std::task::{Context, Poll, Waker};
use thrum_water_model::BodyKind;

const STRIDE: i32 = 8;
const SIDE_I: i32 = 256;
const _: () = assert!(SIDE_I as usize == SIDE);

/// One row of work or a batch of the same size in the flood stack.
/// A full chart resample without a shore sponge charges four per row.
/// Count even a partial final batch in full. Rows of a sweep keep their
/// original summation and connection order across slice boundaries.
pub(super) struct Budget {
    spent: usize,
    quantum: usize,
}

impl Budget {
    pub(super) async fn row(&mut self) {
        if self.spent > 0 && self.spent.is_multiple_of(self.quantum) {
            let mut resume = false;
            poll_fn(|_| {
                if std::mem::replace(&mut resume, true) {
                    Poll::Ready(())
                } else {
                    Poll::Pending
                }
            })
            .await;
        }
        self.spent += SIDE;
    }
}

type Flood = Pin<Box<dyn Future<Output = (Window, usize)> + Send + Sync>>;

struct Request {
    origin: [i32; 2],
    map: Map,
    hollows: Arc<WetHollows>,
    level: usize,
}

impl Request {
    fn build(self, mut work: Window, prior: &Window, quantum: usize) -> Flood {
        let reuse = prior
            .key
            .filter(|(_, revision)| *revision == self.map.query_revision())
            .map(|(origin, _)| (origin, Arc::clone(&prior.wet)));
        Box::pin(async move {
            let mut budget = Budget { spent: 0, quantum };
            work.label(
                &self.map,
                &self.hollows,
                self.origin,
                self.level,
                reuse,
                &mut budget,
            )
            .await;
            (work, budget.spent)
        })
    }

    fn immediate(self, work: Window, prior: &Window) -> (Window, usize) {
        let mut job = self.build(work, prior, usize::MAX);
        match job.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => unreachable!("first preparation has no suspension points"),
        }
    }
}

struct Pending {
    job: Flood,
    ready: Option<Window>,
    remaining: usize,
    quantum: usize,
    spent: usize,
}

impl Pending {
    fn new(request: Request, work: Window, prior: &Window) -> Self {
        let (quantum, remaining) = cadence(prior.carriage.is_some(), request.hollows.is_present());
        Self {
            job: request.build(work, prior, quantum),
            ready: None,
            remaining,
            quantum,
            spent: 0,
        }
    }

    fn advance(&mut self) -> usize {
        self.remaining -= 1;
        if self.ready.is_some() {
            return 0;
        }
        let cost = match self
            .job
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready((window, spent)) => {
                self.ready = Some(window);
                spent - self.spent
            }
            Poll::Pending => self.quantum,
        };
        self.spent += cost;
        cost
    }
}

// Samples, cell interpolation, search and flood each charge up to one
// plane. A current fit and a shore sponge each add three sweeps.
fn cadence(carriage: bool, hollows: bool) -> (usize, usize) {
    if carriage {
        (CELLS, 10)
    } else if hollows {
        (CELLS / 2, 14)
    } else {
        (CELLS / 2, 8)
    }
}

/// The uniform deep sea has one region on the deepest ladder throughout
/// its full stage range. Even a moving window uses the same layer.
fn uniform(map: &Map, level: usize) -> bool {
    let Some(body) = map.body(0) else {
        return false;
    };
    if !matches!(body.kind, BodyKind::Sea) || map.body(1).is_some() {
        return false;
    }
    let depth = f64::from(*DEPTHS[level].last().expect("depth ladder"));
    let bed_max = body.level + body.stage.min - depth;
    map.bed().heights().iter().all(|&h| h <= bed_max)
}

pub(in crate::interaction) struct Schedule {
    pub(in crate::interaction) active: Window,
    spare: Option<Window>,
    next: Option<Request>,
    pending: Option<Pending>,
    uniform: bool,
    /// Cell visits charged on the last select, including synchronous recovery.
    pub(super) work: usize,
}

impl Schedule {
    pub(in crate::interaction) fn new(carriage: bool) -> Self {
        Self {
            active: Window::new(carriage),
            spare: Some(Window::new(carriage)),
            pending: None,
            next: None,
            uniform: false,
            work: 0,
        }
    }

    pub(in crate::interaction) fn reset(&mut self) {
        self.active.key = None;
        self.next = None;
        self.pending = None;
    }

    fn spare(&mut self) -> Window {
        self.spare
            .take()
            .unwrap_or_else(|| Window::new(self.active.carriage.is_some()))
    }

    /// The published layer remains fixed until a complete set's deadline.
    /// The second fine substep reuses this very same selection.
    pub(in crate::interaction) fn select(
        &mut self,
        map: &Map,
        hollows: &Arc<WetHollows>,
        level: usize,
        target: [i32; 2],
        motion: [i32; 2],
    ) -> bool {
        self.next = None;
        self.work = 0;
        let mut changed = false;
        if let Some(pending) = &mut self.pending
            && pending.remaining == 0
        {
            let fresh = pending.ready.take().expect("complete at the fixed lead");
            self.spare = Some(std::mem::replace(&mut self.active, fresh));
            self.pending = None;
            changed = true;
        }
        let active = self.active.key;
        let revision = map.query_revision();
        let delta = active.map_or([0; 2], |(held, _)| {
            std::array::from_fn(|i| target[i] - held[i])
        });
        let request = |origin| Request {
            origin,
            level,
            map: map.clone(),
            hollows: Arc::clone(hollows),
        };
        let current = active.map_or(target, |(held, _)| {
            std::array::from_fn(|i| held[i] + delta[i] / STRIDE * STRIDE)
        });
        if active.is_none() {
            self.uniform = uniform(map, level);
        }
        if self.uniform && active.is_some() {
            self.active.key = Some((current, revision));
            return false;
        }
        // A teleport has no overlapping state. A changed hollow component
        // is a topology cut: accepting the old connection would carry an
        // impulse into another puddle or suppress a newly opened sill.
        let cut = active.is_none_or(|(_, old)| old[1] != revision[1])
            || delta.iter().any(|d| d.abs() >= SIDE_I);
        if cut {
            self.pending = None;
            let spare = self.spare();
            let (fresh, cost) = request(current).immediate(spare, &self.active);
            self.work = cost;
            self.spare = Some(std::mem::replace(&mut self.active, fresh));
            return true;
        }
        if self.pending.is_some() {
            return changed;
        }
        let (held, last) = active.expect("initialised");
        if current == held && last == revision {
            return changed;
        }
        // Centre fine waves on the predicted passage. The short grid can
        // otherwise fall behind a fast launch during its preparation.
        let origin = if level == super::super::FINE {
            let (_, lead) = cadence(self.active.carriage.is_some(), hollows.is_present());
            let look = i32::try_from(lead + lead / 2).expect("bounded lead");
            std::array::from_fn(|i| {
                let drift = (motion[i] * look).clamp(-160, 160);
                held[i] + (delta[i] + drift) / STRIDE * STRIDE
            })
        } else {
            current
        };
        if held != origin || last != revision {
            self.next = Some(request(origin));
        }
        changed
    }

    pub(in crate::interaction) fn origin(&self) -> [i32; 2] {
        self.active.key.expect("prepared window").0
    }

    pub(in crate::interaction) fn submit(&mut self) -> usize {
        if let Some(request) = self.next.take() {
            let spare = self.spare();
            self.pending = Some(Pending::new(request, spare, &self.active));
        }
        let cost = self.pending.as_mut().map_or(0, Pending::advance);
        self.work += cost;
        cost
    }
}

#[cfg(test)]
mod window_labels;
