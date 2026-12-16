//! The water level and a distant connecting sill can round to the same
//! f32, even with metres of water in the hollow beyond it. Compare their
//! ranks on the GPU. Only the cut moves as the water level changes.
pub(super) struct SillOrder(Vec<f64>);

impl SillOrder {
    pub(super) fn new(sills: &[f64]) -> Self {
        let mut sorted = sills
            .iter()
            .copied()
            .filter(|v| v.is_finite())
            .collect::<Vec<_>>();
        sorted.sort_unstable_by(f64::total_cmp);
        sorted.dedup();
        Self(sorted)
    }

    pub(super) fn cut(&self, height: f64) -> f32 {
        // Consecutive positive normal floats preserve the exact order even
        // for beds with more than 2^24 centres. An unreachable centre ranks
        // after every finite sill and can never fall below the level cut.
        let rank = self.0.partition_point(|&sill| sill < height);
        let rank = u32::try_from(rank).expect("GPU bed dimensions");
        f32::from_bits(1.0_f32.to_bits() + rank)
    }
}

#[cfg(test)]
mod tests {
    use super::SillOrder;

    #[test]
    fn inundation_compares_the_unrounded_heights() {
        let sills = [12.5_f64, 12.5_f64.next_up(), f64::INFINITY, 12.5, 10.25];
        let order = SillOrder::new(&sills);
        for centre in sills {
            for stage in sills {
                for level in [stage.next_down(), stage, stage.next_up()] {
                    assert_eq!(order.cut(centre) < order.cut(level), centre < level);
                }
            }
        }
    }
}
