use std::{collections::HashMap, net::IpAddr, time::Duration};

// Fixed from a client's first counted request, rather than a global boundary.
const MINUTE: Duration = Duration::from_secs(60);
// A single minute's accounting has a fixed memory ceiling even across many addresses.
const MAX_ADDRESSES: usize = 65_536;

#[derive(Default)]
pub(crate) struct Rates {
    entries: HashMap<IpAddr, Window>,
    sweep_due: Duration,
}

struct Window {
    until: Duration,
    count: usize,
}

impl Rates {
    pub(crate) fn available(&mut self, address: IpAddr, now: Duration, limit: usize) -> bool {
        if now >= self.sweep_due {
            self.entries.retain(|_, entry| now < entry.until);
            self.sweep_due = now + MINUTE;
        }
        if let Some(entry) = self.entries.get_mut(&address) {
            if now >= entry.until {
                *entry = Window {
                    until: now + MINUTE,
                    count: 0,
                };
            }
            entry.count < limit
        } else {
            self.entries.len() < MAX_ADDRESSES
        }
    }

    pub(crate) fn count(&mut self, address: IpAddr, now: Duration) {
        self.entries
            .entry(address)
            .or_insert(Window {
                until: now + MINUTE,
                count: 0,
            })
            .count += 1;
    }
}
