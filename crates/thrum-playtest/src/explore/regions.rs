//! What the graph of places and steps says that no single play does.

/// Which places lead back to one another: a number for each place, the same for all that do.
#[must_use]
pub fn joined(places: usize, steps: &[(u32, u32)]) -> Vec<u32> {
    // Tarjan's algorithm, with a stack of its own because a way can be thousands of places long.
    let next = after(places, steps);
    let (mut index, mut low) = (vec![u32::MAX; places], vec![0; places]);
    let (mut held, mut stack) = (vec![false; places], Vec::new());
    let (mut joined, mut count, mut found) = (vec![0; places], 0, 0);
    let mut calls: Vec<(usize, usize)> = Vec::new();
    for start in 0..places {
        if index[start] != u32::MAX {
            continue;
        }
        calls.push((start, 0));
        while let Some((at, step)) = calls.pop() {
            if step == 0 {
                (index[at], low[at]) = (count, count);
                count += 1;
                stack.push(at);
                held[at] = true;
            }
            if let Some(&to) = next[at].get(step) {
                calls.push((at, step + 1));
                if index[to] == u32::MAX {
                    calls.push((to, 0));
                } else if held[to] {
                    low[at] = low[at].min(index[to]);
                }
                continue;
            }
            if low[at] == index[at] {
                while let Some(member) = stack.pop() {
                    held[member] = false;
                    joined[member] = found;
                    if member == at {
                        break;
                    }
                }
                found += 1;
            }
            if let Some(&(above, _)) = calls.last() {
                low[above] = low[above].min(low[at]);
            }
        }
    }
    joined
}

/// How many of `places` each cell leads to by steps that were seen, its own among them. `of` says
/// which place a cell is at, since one place is a cell in each state of the game.
#[must_use]
pub fn spans(of: &[u32], places: usize, steps: &[(u32, u32)]) -> Vec<usize> {
    let joined = joined(of.len(), steps);
    let count = joined.iter().max().map_or(0, |last| *last as usize + 1);
    let mut next = vec![Vec::new(); count];
    for &(from, to) in steps {
        let (from, to) = (joined[from as usize], joined[to as usize]);
        if from != to {
            next[from as usize].push(to as usize);
        }
    }
    let words = places.div_ceil(64);
    let mut reached: Vec<Vec<u64>> = vec![Vec::new(); count];
    let mut own = vec![Vec::new(); count];
    for (place, group) in of.iter().zip(&joined) {
        own[*group as usize].push(*place as usize);
    }
    // A group is numbered after every group it leads to.
    for group in 0..count {
        let mut here = vec![0_u64; words];
        for place in &own[group] {
            here[place / 64] |= 1 << (place % 64);
        }
        for to in &next[group] {
            for (word, more) in here.iter_mut().zip(&reached[*to]) {
                *word |= more;
            }
        }
        reached[group] = here;
    }
    let sizes: Vec<usize> = reached
        .iter()
        .map(|places| places.iter().map(|word| word.count_ones() as usize).sum())
        .collect();
    joined.iter().map(|group| sizes[*group as usize]).collect()
}

/// Every cell this one leads to by steps that were seen, itself first. `after` is
/// [`after`]'s.
#[must_use]
pub fn from(cell: u32, after: &[Vec<usize>]) -> Vec<u32> {
    let mut found = vec![cell];
    let mut known = std::collections::HashSet::from([cell as usize]);
    let mut next = 0;
    while let Some(&at) = found.get(next) {
        next += 1;
        for &to in &after[at as usize] {
            if known.insert(to) {
                found.push(index(to));
            }
        }
    }
    found
}

/// Whether each place leads, by steps that were seen, to one of `ends`.
#[must_use]
pub fn leads_to(places: usize, steps: &[(u32, u32)], ends: &[u32]) -> Vec<bool> {
    let back: Vec<_> = steps.iter().map(|&(from, to)| (to, from)).collect();
    let before = after(places, &back);
    let mut leads = vec![false; places];
    let mut open: Vec<usize> = ends.iter().map(|&end| end as usize).collect();
    while let Some(at) = open.pop() {
        if !std::mem::replace(&mut leads[at], true) {
            open.extend(before[at].iter().filter(|before| !leads[**before]));
        }
    }
    leads
}

/// Where the steps from each cell go.
#[must_use]
pub fn after(places: usize, steps: &[(u32, u32)]) -> Vec<Vec<usize>> {
    let mut after = vec![Vec::new(); places];
    for &(from, to) in steps {
        after[from as usize].push(to as usize);
    }
    after
}

fn index(place: usize) -> u32 {
    u32::try_from(place).expect("fewer places than an index holds")
}

#[cfg(test)]
mod tests {
    use super::{after, from, leads_to, spans};

    #[test]
    fn a_room_that_locks_leads_to_itself_alone_and_to_no_end() {
        // 0-1-2 are a hall. 3 and 4 are a room whose door locks. 5 is the way out, which ends.
        let steps = [
            (0, 1),
            (1, 0),
            (1, 2),
            (2, 1),
            (1, 3),
            (3, 4),
            (4, 3),
            (2, 5),
        ];
        let of = [0, 1, 2, 3, 4, 5];
        assert_eq!(spans(&of, 6, &steps), [6, 6, 6, 2, 2, 1]);
        assert_eq!(from(3, &after(6, &steps)), [3, 4]);
        assert_eq!(
            leads_to(6, &steps, &[5]),
            [true, true, true, false, false, true]
        );
        // The same room again in another state of the game, which counting leads to. It is as small.
        let steps = [
            (0, 1),
            (1, 0),
            (1, 2),
            (2, 3),
            (3, 2),
            (2, 4),
            (4, 5),
            (5, 4),
        ];
        let of = [0, 1, 2, 3, 2, 3];
        assert_eq!(spans(&of, 4, &steps), [4, 4, 2, 2, 2, 2]);
    }

    #[test]
    fn a_long_way_needs_no_deep_stack() {
        let places = 20_000_u32;
        let steps: Vec<_> = (1..places).map(|at| (at - 1, at)).collect();
        let of: Vec<u32> = (0..places).map(|at| at % 100).collect();
        assert_eq!(spans(&of, 100, &steps)[0], 100);
        assert_eq!(spans(&[], 0, &[]), [0_usize; 0]);
    }
}
