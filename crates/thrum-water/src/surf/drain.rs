//! Optical residue derived from the same periodic swash as the surface.
//! One bit per solved phase, never a second history stepped by the renderer.
use thrum_water_model::BreakerRun;

const PHASES: usize = 128;
const WORDS: usize = PHASES / u32::BITS as usize;
type Record = [u32; WORDS];

// A film one capillary length deep can supply a smooth interface. A
// smaller residual film can drain but cannot refill an entire pixel.
const CAPILLARY_DEPTH: f32 = 0.002_724;

fn masks(size: [usize; 2], states: &[[f32; 4]]) -> Vec<Record> {
    let count = size[0] * size[1];
    let mut wet = vec![[0; WORDS]; count];
    for (phase, step) in states.chunks_exact(count).enumerate() {
        // The first sample is the END of the first interval.
        let bit = (phase + 1) % PHASES;
        for (history, sample) in wet.iter_mut().zip(step) {
            if sample[0] >= CAPILLARY_DEPTH {
                history[bit / 32] |= 1 << (bit % 32);
            }
        }
    }
    wet
}

// Approximate the length over which the draining layer can feed itself
// by the excursion of the connected waterline, in survey intervals.
// Isolated hollows uphill cannot extend that supply.
fn excursion(line: &[Record]) -> u32 {
    let last = line.iter().take_while(|r| **r != [0; WORDS]).count();
    let first = line.iter().take_while(|r| **r == [u32::MAX; WORDS]).count();
    u32::try_from((last - first).max(1)).expect("bounded strip")
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "same survey and incident component as SurfRecord"
)]
pub(super) fn records(run: &BreakerRun) -> Option<Vec<Record>> {
    let beach = run.runup()?;
    let [nx, ny, phases] = beach.size();
    if phases != PHASES {
        return None;
    }
    let (origin, axis) = run.transect();
    let (wave, level) = run.incident();
    let (start, _) = run.grid();
    let [x, z] = wave.wave_vector;
    let values = |v: [f64; 4]| v.map(|a| (a as f32).to_bits());
    let wet = masks([nx, ny], beach.samples());
    let mut table = vec![
        values([origin[0], origin[1], axis[0], axis[1]]),
        values([x, z, wave.amplitude, wave.frequency()]),
        values(beach.grid()),
        [
            u32::try_from(nx).ok()?,
            u32::try_from(ny).ok()?,
            (level as f32).to_bits(),
            (start as f32).to_bits(),
        ],
        [0; WORDS],
        [0; WORDS],
    ];
    // Each line starts with its own drainage length. Leave the last
    // incomplete storage record padded, so the cavity still starts on
    // its original 48-byte alignment.
    for line in wet.chunks_exact(nx) {
        table.push([excursion(line), 0, 0, 0]);
        table.extend_from_slice(line);
    }
    table.resize(table.len().next_multiple_of(3), [0; WORDS]);
    Some(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_wet_interval_recharges_the_coating_across_the_period_boundary() {
        let mut states = Vec::new();
        for phase in 1..=PHASES {
            for depth in [
                0.2,
                if [31, 32, 63, 127, 128].contains(&phase) {
                    0.005
                } else {
                    -0.05
                },
                0.001,
                0.1,
            ] {
                states.push([depth, 0., 0., 0.]);
            }
        }
        let wet = masks([4, 1], &states);
        let high = 1 << 31;
        assert_eq!(wet[0], [u32::MAX; 4]);
        assert_eq!(wet[1], [1 | high, 1 | high, 0, high]);
        assert_eq!(wet[2], [0; 4]);
        assert_eq!(excursion(&wet), 1);
    }
}
