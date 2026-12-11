//! Step 4, first half: partition the walkable spans into monotone regions.

use std::collections::BTreeMap;

use crate::field::{Field, NONE};

/// Marks a region of the padded border, which belongs to a neighbouring tile.
pub(crate) const BORDER_REGION: u32 = 0x8000;

const NO_NEIGHBOR: u32 = u32::MAX;

#[derive(Clone, Copy, Default)]
struct Sweep {
    count: u32,
    neighbor: u32,
    id: u32,
}

#[derive(Default)]
pub(crate) struct Regions {
    sweeps: Vec<Sweep>,
    previous: Vec<u32>,
}

impl Regions {
    /// Paint the border strips, sweep each row into runs and join a run to the
    /// region below it when that region continues into this run alone.
    pub(crate) fn build(&mut self, field: &mut Field, border: i32, min_area: usize) {
        let w = field.width;
        for span in &mut field.spans {
            span.region = 0;
        }
        let mut id = 1;
        if border > 0 {
            let b = border.min(w);
            for (x0, x1, z0, z1) in [
                (0, b, 0, w),
                (w - b, w, 0, w),
                (0, w, 0, b),
                (0, w, w - b, w),
            ] {
                paint(field, [x0, x1], [z0, z1], id | BORDER_REGION);
                id += 1;
            }
        }
        for z in border..w - border {
            self.previous.clear();
            self.previous.resize(id as usize + 1, 0);
            self.sweeps.clear();
            self.sweeps.push(Sweep::default());
            for x in border..w - border {
                for i in field.column(x, z) {
                    let span = field.spans[i];
                    if !span.open {
                        continue;
                    }
                    let mut run = 0;
                    if span.con[0] != NONE {
                        let other = field.spans[span.con[0] as usize];
                        if other.region & BORDER_REGION == 0 && other.key() == span.key() {
                            run = other.region;
                        }
                    }
                    if run == 0 {
                        run = u32::try_from(self.sweeps.len()).unwrap_or(u32::MAX);
                        self.sweeps.push(Sweep::default());
                    }
                    if span.con[3] != NONE {
                        let other = field.spans[span.con[3] as usize];
                        let below = if other.key() == span.key() {
                            other.region
                        } else {
                            0
                        };
                        if below != 0 && below & BORDER_REGION == 0 {
                            let sweep = &mut self.sweeps[run as usize];
                            if sweep.neighbor == 0 || sweep.neighbor == below {
                                sweep.neighbor = below;
                                sweep.count += 1;
                                self.previous[below as usize] += 1;
                            } else {
                                sweep.neighbor = NO_NEIGHBOR;
                            }
                        }
                    }
                    field.spans[i].region = run;
                }
            }
            for sweep in self.sweeps.iter_mut().skip(1) {
                if sweep.neighbor != NO_NEIGHBOR
                    && sweep.neighbor != 0
                    && self.previous[sweep.neighbor as usize] == sweep.count
                {
                    sweep.id = sweep.neighbor;
                } else {
                    sweep.id = id;
                    id += 1;
                }
            }
            let runs = self.sweeps.len();
            for x in border..w - border {
                for i in field.column(x, z) {
                    let region = field.spans[i].region;
                    if region > 0 && (region as usize) < runs && region & BORDER_REGION == 0 {
                        field.spans[i].region = self.sweeps[region as usize].id;
                    }
                }
            }
        }
        remove_specks(field, min_area);
    }
}

fn paint(field: &mut Field, x: [i32; 2], z: [i32; 2], region: u32) {
    for zz in z[0]..z[1] {
        for xx in x[0]..x[1] {
            for i in field.column(xx, zz) {
                if field.spans[i].open {
                    field.spans[i].region = region;
                }
            }
        }
    }
}

/// Drop each island of connected regions smaller than `min_area` spans that
/// does not reach the border.
fn remove_specks(field: &mut Field, min_area: usize) {
    let mut area: BTreeMap<u32, usize> = BTreeMap::new();
    let mut links: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut touches_border: BTreeMap<u32, bool> = BTreeMap::new();
    for span in &field.spans {
        let region = span.region;
        if region == 0 || region & BORDER_REGION != 0 {
            continue;
        }
        *area.entry(region).or_default() += 1;
        if span.gate != crate::field::NO_GATE {
            // A gate's ground is never dropped for being small.
            touches_border.insert(region, true);
        }
        for con in span.con {
            if con == NONE {
                continue;
            }
            let other = field.spans[con as usize].region;
            if other & BORDER_REGION != 0 {
                touches_border.insert(region, true);
            } else if other != 0 && other != region {
                links.entry(region).or_default().push(other);
            }
        }
    }
    let mut removed = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for &start in area.keys() {
        if !seen.insert(start) {
            continue;
        }
        let mut island = vec![start];
        let mut next = 0;
        while next < island.len() {
            let region = island[next];
            next += 1;
            for &other in links.get(&region).map_or(&[][..], Vec::as_slice) {
                if seen.insert(other) {
                    island.push(other);
                }
            }
        }
        let spans: usize = island.iter().map(|r| area[r]).sum();
        let border = island.iter().any(|r| touches_border.contains_key(r));
        if spans < min_area && !border {
            removed.extend(island);
        }
    }
    if !removed.is_empty() {
        removed.sort_unstable();
        for span in &mut field.spans {
            if removed.binary_search(&span.region).is_ok() {
                span.region = 0;
            }
        }
    }
}
