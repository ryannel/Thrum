//! Development conditioner around any real `Link`, applying one-way delay, jitter and loss in both
//! directions just as `Memory` does. Compiled only under the `conditioner` feature.

use std::collections::VecDeque;

use crate::{
    CloseReason, Event, Lane, Link, LinkError, Profile,
    memory::{Conditioner, random, validate},
};

const WINDOW: usize = 16;

#[derive(Debug)]
struct Flight {
    due: u64,
    queued: u64,
    direction: usize,
    lane: Lane,
    bytes: Vec<u8>,
}

#[derive(Debug, Default)]
struct DelayWindow {
    samples: VecDeque<u64>,
    sum: u64,
}

impl DelayWindow {
    fn push(&mut self, ms: u64) {
        if self.samples.len() == WINDOW
            && let Some(old) = self.samples.pop_front()
        {
            self.sum = self.sum.saturating_sub(old);
        }
        self.samples.push_back(ms);
        self.sum = self.sum.saturating_add(ms);
    }

    fn average_us(&self) -> Option<u64> {
        let len = u64::try_from(self.samples.len()).ok()?;
        (len > 0).then(|| self.sum.saturating_mul(1_000) / len)
    }
}

/// A real `Link` wrapped in `TRANSPORT`'s one-way conditioner in both directions.
///
/// Direction 0 is outbound (`outer` -> `inner`); direction 1 is inbound (`inner` -> `outer`).
/// Because both directions apply the configured one-way delay, jitter and loss independently,
/// measured round-trip time rises by approximately `2 * delay_ms`.
#[derive(Debug)]
pub struct ConditionedLink {
    inner: Link,
    outer: Link,
    profile: Profile,
    conditioner: Conditioner,
    random: u64,
    now: u64,
    reliable_due: [u64; 2],
    flight: Vec<Flight>,
    delay_us: [DelayWindow; 2],
    datagrams_sent: u64,
    datagrams_lost: u64,
}

impl ConditionedLink {
    /// Wrap an existing `Link` in a conditioner. Returns the conditioned handle to hand to the
    /// session and the driver that pumps messages between the two links.
    ///
    /// # Errors
    /// Returns `InvalidProfile` if `conditioner` has out-of-range parameters.
    ///
    /// # Panics
    /// Panics if the inner link's state was poisoned.
    pub fn wrap(inner: Link, conditioner: Conditioner) -> Result<(Link, Self), LinkError> {
        validate(conditioner)?;
        let (profile, clock, clock_fn, already_open, already_closed) = {
            let state = inner.state.lock().expect("link state poisoned");
            (
                state.profile.clone(),
                state.clock,
                state.clock_fn,
                state.open,
                state.closed.clone(),
            )
        };
        let outer = Link::new(profile.clone());
        {
            let mut state = outer.state.lock().expect("link state poisoned");
            state.clock = clock;
            state.clock_fn = clock_fn;
            if already_open {
                state.opened();
            }
            if let Some(reason) = already_closed {
                state.close(reason);
            }
        }
        let driver = Self {
            inner,
            outer: outer.io(),
            profile,
            conditioner,
            random: conditioner.seed,
            now: 0,
            reliable_due: [0; 2],
            flight: Vec::new(),
            delay_us: [DelayWindow::default(), DelayWindow::default()],
            datagrams_sent: 0,
            datagrams_lost: 0,
        };
        Ok((outer, driver))
    }

    /// Update the conditioner for newly handed-on messages, preserving in-flight packets and RNG.
    ///
    /// # Errors
    /// Returns `InvalidProfile` if `conditioner` has out-of-range parameters.
    pub fn recondition(&mut self, mut conditioner: Conditioner) -> Result<(), LinkError> {
        validate(conditioner)?;
        conditioner.seed = self.conditioner.seed;
        self.conditioner = conditioner;
        self.datagrams_sent = 0;
        self.datagrams_lost = 0;
        Ok(())
    }

    /// Return the current conditioner settings.
    #[must_use]
    pub const fn conditions(&self) -> Conditioner {
        self.conditioner
    }

    /// Return the underlying real link.
    #[must_use]
    pub const fn inner(&self) -> &Link {
        &self.inner
    }

    /// Return the conditioned link handed to the session.
    #[must_use]
    pub const fn outer(&self) -> &Link {
        &self.outer
    }

    /// Return the measured round-trip time in microseconds, combining the underlying transport
    /// RTT (when reported) with the observed outbound and inbound conditioner flight delays.
    #[must_use]
    pub fn measured_rtt_us(&self, now_ms: u64) -> Option<u64> {
        let base = self.inner.counters(now_ms).rtt_us;
        let out_us = self.delay_us[0].average_us();
        let in_us = self.delay_us[1].average_us();
        match (base, out_us, in_us) {
            (None, None, None) => None,
            (base, out_us, in_us) => Some(
                base.unwrap_or(0)
                    .saturating_add(out_us.unwrap_or(0))
                    .saturating_add(in_us.unwrap_or(0)),
            ),
        }
    }

    /// Return `(lost, sent)` packet counts for conditioned datagrams, falling back to the
    /// underlying link's counters when no conditioned datagrams have been observed yet.
    #[must_use]
    pub fn loss_counts(&self, now_ms: u64) -> (u64, u64) {
        if self.datagrams_sent > 0 {
            return (self.datagrams_lost, self.datagrams_sent);
        }
        let counts = self.inner.counters(now_ms);
        (
            counts.packets_lost.unwrap_or(0),
            counts.packets_sent.unwrap_or(0),
        )
    }

    /// Pump lifecycle events, outbound messages, inbound messages and due flights at `now_ms`.
    ///
    /// # Panics
    /// Panics if link state was poisoned.
    pub fn pump(&mut self, now_ms: u64) {
        let now = now_ms.max(self.now);
        self.now = now;

        // 1. Propagate local close from outer -> inner.
        let outer_closed = self
            .outer
            .state
            .lock()
            .expect("link state poisoned")
            .closed
            .clone();
        if let Some(reason) = outer_closed {
            let code = match reason {
                CloseReason::Local(code) => code,
                _ => 0,
            };
            self.inner.close(code);
            self.flight.clear();
            return;
        }

        // 2. Propagate lifecycle events from inner -> outer.
        while let Some(event) = self.inner.event() {
            let mut state = self.outer.state.lock().expect("link state poisoned");
            match event {
                Event::Open => state.opened(),
                Event::Closed(reason) => {
                    state.close(reason);
                    self.flight.clear();
                    return;
                }
            }
        }
        // Also catch inner open/close if the inner event was already drained before wrap.
        {
            let (inner_open, inner_closed) = {
                let mut s = self.inner.state.lock().expect("link state poisoned");
                s.check_alive();
                (s.open, s.closed.clone())
            };
            let mut state = self.outer.state.lock().expect("link state poisoned");
            if inner_open && !state.open && state.closed.is_none() {
                state.opened();
            }
            if let Some(reason) = inner_closed {
                state.close(reason);
                self.flight.clear();
                return;
            }
        }

        // 3. Drain outbound messages from outer -> schedule for direction 0.
        let mut outbound = Vec::new();
        {
            let mut state = self.outer.state.lock().expect("link state poisoned");
            // Queued datagrams carry the outer link's own clock when it has one (a socket
            // link's, started at connect), which need not be the caller's clock.
            let queued_now = state.time(now);
            state.expire(queued_now);
            if state.open {
                let mut reliable_in_flight: usize = self
                    .flight
                    .iter()
                    .filter(|f| f.direction == 0 && f.lane == Lane::Reliable)
                    .map(|f| f.bytes.len())
                    .sum();
                while reliable_in_flight + state.outbound[0].front().map_or(0, |m| m.bytes.len())
                    <= self.profile.reliable_bytes
                {
                    let Some(bytes) = state.pop(Lane::Reliable) else {
                        break;
                    };
                    reliable_in_flight += bytes.len();
                    outbound.push((Lane::Reliable, bytes));
                }
                while let Some(bytes) = state.pop(Lane::Datagram) {
                    outbound.push((Lane::Datagram, bytes));
                }
            }
        }
        for (lane, bytes) in outbound {
            self.schedule(0, lane, bytes, now);
        }

        // 4. Drain inbound messages from inner -> schedule for direction 1.
        while let Some(bytes) = self.inner.receive(Lane::Reliable) {
            self.schedule(1, Lane::Reliable, bytes, now);
        }
        while let Some(bytes) = self.inner.receive(Lane::Datagram) {
            self.schedule(1, Lane::Datagram, bytes, now);
        }

        // 5. Deliver due flights in chronological order, preserving reliable order per direction.
        self.flight.sort_by_key(|f| f.due);
        let mut index = 0;
        let mut blocked = [false; 2];
        while index < self.flight.len() {
            if self.flight[index].due > now {
                break;
            }
            let direction = self.flight[index].direction;
            let lane = self.flight[index].lane;
            if lane == Lane::Reliable && blocked[direction] {
                index += 1;
                continue;
            }
            let queued = self.flight[index].queued;
            let accepted = if direction == 0 {
                match self.inner.send(lane, &self.flight[index].bytes, now) {
                    Err(LinkError::Full) => false,
                    Ok(()) | Err(_) => true,
                }
            } else {
                self.outer
                    .state
                    .lock()
                    .expect("link state poisoned")
                    .receive(lane, self.flight[index].bytes.clone())
            };
            if accepted || lane == Lane::Datagram {
                if accepted {
                    self.delay_us[direction].push(now.saturating_sub(queued));
                }
                self.flight.remove(index);
            } else {
                blocked[direction] = true;
                index += 1;
            }
        }

        // 6. Refresh outer link's transport counters with measured conditioned RTT and loss.
        let inner_counts = self.inner.counters(now);
        let rtt_us = self.measured_rtt_us(now);
        let (lost, sent) = self.loss_counts(now);
        let mut state = self.outer.state.lock().expect("link state poisoned");
        state.counts.rtt_us = rtt_us;
        state.counts.packets_sent = Some(sent);
        state.counts.packets_lost = Some(lost);
        state.counts.wire_bytes = inner_counts.wire_bytes;
    }

    fn schedule(&mut self, direction: usize, lane: Lane, bytes: Vec<u8>, now: u64) {
        if lane == Lane::Datagram {
            self.datagrams_sent = self.datagrams_sent.saturating_add(1);
            let in_flight: usize = self
                .flight
                .iter()
                .filter(|f| f.lane == Lane::Datagram && f.direction == direction)
                .map(|f| f.bytes.len())
                .sum();
            if in_flight + bytes.len() > self.profile.datagram_bytes {
                self.datagrams_lost = self.datagrams_lost.saturating_add(1);
                return;
            }
        }
        let lost = random(&mut self.random) % 1_000_000 < u64::from(self.conditioner.loss_ppm);
        if lost && lane == Lane::Datagram {
            self.datagrams_lost = self.datagrams_lost.saturating_add(1);
            return;
        }
        let delay = self.conditioner.delay_ms - self.conditioner.jitter_ms
            + random(&mut self.random) % (2 * self.conditioner.jitter_ms + 1);
        let mut due = now.saturating_add(delay);
        if lane == Lane::Reliable {
            due = due.saturating_add(if lost {
                self.conditioner.delay_ms.saturating_mul(2)
            } else {
                0
            });
            due = due.max(self.reliable_due[direction]);
            self.reliable_due[direction] = due;
        }
        self.flight.push(Flight {
            due,
            queued: now,
            direction,
            lane,
            bytes,
        });
    }
}

/// A game that lets both handles go at once still tells the peer the code its own end closed with.
impl Drop for ConditionedLink {
    fn drop(&mut self) {
        let closed = self
            .outer
            .state
            .lock()
            .map_or(None, |state| state.closed.clone());
        if let Some(CloseReason::Local(code)) = closed {
            self.inner.close(code);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Memory;

    fn zero_conditioner() -> Conditioner {
        Conditioner {
            delay_ms: 0,
            jitter_ms: 0,
            loss_ppm: 0,
            ..Conditioner::default()
        }
    }

    #[test]
    fn delay_raises_measured_rtt_by_twice_one_way_delay() {
        let mut memory = Memory::new(Profile::default(), zero_conditioner()).unwrap();
        let [client_inner, host] = memory.connect().unwrap();
        memory.advance(0);
        let (client, mut cond) = ConditionedLink::wrap(
            client_inner,
            Conditioner {
                delay_ms: 60,
                jitter_ms: 0,
                loss_ppm: 0,
                ..Conditioner::default()
            },
        )
        .unwrap();
        cond.pump(0);
        assert!(client.is_open());

        client.send(Lane::Datagram, b"ping", 0).unwrap();
        cond.pump(0);
        memory.advance(0);
        assert!(host.receive(Lane::Datagram).is_none());

        cond.pump(59);
        memory.advance(59);
        assert!(host.receive(Lane::Datagram).is_none());

        cond.pump(60);
        memory.advance(60);
        assert_eq!(
            host.receive(Lane::Datagram).as_deref(),
            Some(b"ping".as_slice())
        );

        host.send(Lane::Datagram, b"pong", 60).unwrap();
        memory.advance(60);
        cond.pump(60);
        assert!(client.receive(Lane::Datagram).is_none());

        cond.pump(119);
        assert!(client.receive(Lane::Datagram).is_none());

        cond.pump(120);
        assert_eq!(
            client.receive(Lane::Datagram).as_deref(),
            Some(b"pong".as_slice())
        );
        assert_eq!(cond.measured_rtt_us(120), Some(120_000));
        assert_eq!(client.counters(120).rtt_us, Some(120_000));
    }

    #[test]
    fn loss_and_recondition_preserve_reliable_order_and_report_counts() {
        let mut memory = Memory::new(Profile::default(), zero_conditioner()).unwrap();
        let [client_inner, host] = memory.connect().unwrap();
        memory.advance(0);
        let (client, mut cond) = ConditionedLink::wrap(
            client_inner,
            Conditioner {
                delay_ms: 20,
                jitter_ms: 5,
                loss_ppm: 250_000,
                ..Conditioner::default()
            },
        )
        .unwrap();
        cond.pump(0);

        for i in 0_u8..40 {
            client.send(Lane::Reliable, &[i], u64::from(i)).unwrap();
            client.send(Lane::Datagram, &[i], u64::from(i)).unwrap();
            cond.pump(u64::from(i));
            memory.advance(u64::from(i));
        }
        let (lost, sent) = cond.loss_counts(40);
        assert_eq!(sent, 40);
        assert!(
            lost > 0 && lost < 40,
            "expected partial datagram loss: {lost}/{sent}"
        );
        cond.recondition(zero_conditioner()).unwrap();
        assert_eq!(cond.loss_counts(40), (0, 0));
        for t in 40..300 {
            cond.pump(t);
            memory.advance(t);
        }
        let mut reliable = Vec::new();
        while let Some(bytes) = host.receive(Lane::Reliable) {
            reliable.push(bytes[0]);
        }
        assert_eq!(reliable, (0_u8..40).collect::<Vec<_>>());
    }

    #[test]
    fn a_socket_clock_link_wrapped_long_after_the_caller_clock_started_still_sends_datagrams() {
        let mut memory = Memory::new(Profile::default(), zero_conditioner()).unwrap();
        let [client_inner, host] = memory.connect().unwrap();
        memory.advance(10_000);
        // A socket link measures queue age from its own connect, here 10 s after the
        // caller's clock began.
        let (client, mut cond) = ConditionedLink::wrap(client_inner, zero_conditioner()).unwrap();
        client.state.lock().unwrap().clock = Some(std::time::Instant::now());
        cond.pump(10_000);
        assert!(client.is_open());
        client.send(Lane::Datagram, b"report", 10_016).unwrap();
        cond.pump(10_016);
        memory.advance(10_016);
        assert_eq!(
            host.receive(Lane::Datagram).as_deref(),
            Some(b"report".as_slice())
        );
    }
}
