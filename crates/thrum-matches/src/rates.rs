use std::{
    collections::{HashMap, VecDeque},
    net::IpAddr,
    time::Duration,
};

// Fixed from a client's first counted request, rather than a global boundary.
const MINUTE: Duration = Duration::from_secs(60);
// A single minute's accounting has a fixed memory ceiling even across many addresses.
const MAX_ADDRESSES: usize = 65_536;

/// How many requests each client made in the minute from its first.
#[derive(Default)]
pub(crate) struct Rates {
    counts: HashMap<IpAddr, usize>,
    /// Every counted client and when its minute ends, the oldest first.
    ends: VecDeque<(Duration, IpAddr)>,
}

impl Rates {
    pub(crate) fn available(&mut self, address: IpAddr, now: Duration, limit: usize) -> bool {
        while self.ends.front().is_some_and(|(end, _)| now >= *end) {
            self.forget_oldest();
        }
        self.counts.get(&address).is_none_or(|count| *count < limit)
    }

    pub(crate) fn count(&mut self, address: IpAddr, now: Duration) {
        if let Some(count) = self.counts.get_mut(&address) {
            *count += 1;
            return;
        }
        // Somebody with very many addresses costs the oldest its count, never a new client its turn.
        if self.ends.len() == MAX_ADDRESSES {
            self.forget_oldest();
        }
        self.counts.insert(address, 1);
        self.ends.push_back((now + MINUTE, address));
    }

    fn forget_oldest(&mut self) {
        if let Some((_, address)) = self.ends.pop_front() {
            self.counts.remove(&address);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Duration = Duration::from_secs(5);

    #[test]
    fn a_minute_runs_from_each_clients_first_request() {
        let mut rates = Rates::default();
        let [one, other] = [1, 2].map(|last| IpAddr::from([192, 0, 2, last]));
        rates.count(one, START);
        rates.count(other, START + MINUTE / 2);
        rates.count(one, START + MINUTE / 2);
        assert!(!rates.available(one, START + MINUTE / 2, 2));
        assert!(rates.available(one, START + MINUTE, 1));
        assert!(!rates.available(other, START + MINUTE, 1));
        assert!(rates.available(other, START + MINUTE * 3 / 2, 1));
        assert!(rates.counts.is_empty() && rates.ends.is_empty());
    }

    #[test]
    fn a_full_table_forgets_the_oldest_and_still_counts_the_newest() {
        let mut rates = Rates::default();
        let address = |index: usize| IpAddr::from(u32::try_from(index).unwrap().to_be_bytes());
        for index in 0..MAX_ADDRESSES {
            rates.count(address(index), START);
        }
        let new = address(MAX_ADDRESSES);
        assert!(rates.available(new, START, 1));
        rates.count(new, START);
        assert!(!rates.available(new, START, 1));
        assert!(rates.available(address(0), START, 1));
        assert!(!rates.available(address(1), START, 1));
        assert_eq!(rates.counts.len(), MAX_ADDRESSES);
    }
}
