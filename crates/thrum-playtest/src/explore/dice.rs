//! The chances of the player that explores, apart from the game's own.

/// A small generator (SplitMix64) whose draws depend on its seed alone, on every machine.
///
/// It is no source of a game's chances: those are the SDK's `Random`, which the world holds.
#[derive(Clone, Copy, Debug)]
pub struct Dice(u64);

impl Dice {
    /// Dice of their own for these numbers, such as a seed and an attempt.
    #[must_use]
    pub fn of(parts: &[u64]) -> Self {
        let mut dice = Self(0x7468_7275_6d00_0001);
        for part in parts {
            dice.0 ^= part.wrapping_mul(0x9e37_79b9_7f4a_7c15);
            dice.0 = dice.draw();
        }
        dice
    }

    /// The next 64 bits.
    pub const fn draw(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// A number from 0 up to 1.
    #[expect(
        clippy::cast_precision_loss,
        reason = "53 bits are what an f64 holds exactly"
    )]
    pub const fn share(&mut self) -> f64 {
        (self.draw() >> 11) as f64 / (1_u64 << 53) as f64
    }

    /// Whether something of this chance happens.
    pub const fn chance(&mut self, chance: f64) -> bool {
        self.share() < chance
    }

    /// A whole number below `count`, and 0 where that is 0.
    pub const fn below(&mut self, count: usize) -> usize {
        if count == 0 {
            return 0;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a remainder is below the count, which fits"
        )]
        {
            (self.draw() % count as u64) as usize
        }
    }

    /// Which of these weights is drawn, each as often as it is heavy. None where all are nothing.
    pub fn weighed(&mut self, weights: impl Iterator<Item = f64> + Clone) -> Option<usize> {
        let whole: f64 = weights.clone().sum();
        if whole.is_nan() || whole <= 0.0 {
            return None;
        }
        let mut left = self.share() * whole;
        let mut last = None;
        for (index, weight) in weights.enumerate() {
            if weight > 0.0 {
                last = Some(index);
                if left < weight {
                    break;
                }
                left -= weight;
            }
        }
        last
    }
}

#[cfg(test)]
mod tests {
    use super::Dice;

    #[test]
    fn dice_repeat_and_draw_by_weight() {
        let draws = |seed| {
            let mut dice = Dice::of(&[seed, 4]);
            (0..5).map(|_| dice.below(1000)).collect::<Vec<_>>()
        };
        assert_eq!(draws(1), draws(1));
        assert_ne!(draws(1), draws(2));
        let mut dice = Dice::of(&[3]);
        let mut hits = [0; 3];
        for _ in 0..4000 {
            hits[dice.weighed([1.0, 0.0, 3.0].into_iter()).unwrap()] += 1;
        }
        assert_eq!(hits[1], 0);
        assert!((2800..3200).contains(&hits[2]), "{hits:?}");
        assert_eq!(dice.weighed([0.0].into_iter()), None);
    }
}
