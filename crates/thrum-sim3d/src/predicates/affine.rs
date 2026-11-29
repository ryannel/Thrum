use thrum_core::profile::Number;

use crate::n;

const RADIX_BITS: i32 = 12;
const RADIX: i32 = 1 << RADIX_BITS;
const MASK: u32 = 0xfff;
const LOWEST_EXPONENT: i32 = -300;

/// Compare the unrounded affine sum with the closed interval. Binary32
/// products can fall below the smallest Number or exceed the range of a
/// compensated product when differently scaled terms cancel. Keep exact
/// signed radix digits as Numbers, indexing the digits by binary exponent.
pub(crate) fn within(
    origin: Number,
    offsets: impl IntoIterator<Item = (Number, Number)>,
    bound: Number,
) -> bool {
    // Products of finite binary32 operands fit between 2^-298 and 2^256.
    // There is room above that range for the small sum and its carries.
    let mut sum = Digits([Number::ZERO; 48]);
    sum.add_product(origin, Number::ONE);
    for (scale, coordinate) in offsets {
        sum.add_product(scale, coordinate);
    }
    sum.add_product(-bound, Number::ONE);
    if sum.sign() > Number::ZERO {
        return false;
    }
    sum.add_product(bound + bound, Number::ONE);
    sum.sign() >= Number::ZERO
}

struct Digits([Number; 48]);

impl Digits {
    fn add_product(&mut self, a: Number, b: Number) {
        if a == Number::ZERO || b == Number::ZERO {
            return;
        }
        let [a_low, a_high] = significand(a);
        let [b_low, b_high] = significand(b);
        let sign = if (a.to_bits() ^ b.to_bits()) >> 31 == 0 {
            Number::ONE
        } else {
            -Number::ONE
        };
        let exponent = exponent(a) + exponent(b);
        for (word, power) in [
            (a_low * b_low, exponent),
            (a_low * b_high, exponent + RADIX_BITS),
            (a_high * b_low, exponent + RADIX_BITS),
            (a_high * b_high, exponent + 2 * RADIX_BITS),
        ] {
            // A product of two 12-bit digits is exact in a Number. Partition
            // it before shifting so the digit plus its carry also stays exact.
            let high = (word / n(RADIX)).trunc();
            self.add_digit(sign * (word - high * n(RADIX)), power);
            self.add_digit(sign * high, power + RADIX_BITS);
        }
    }

    fn add_digit(&mut self, digit: Number, exponent: i32) {
        let shift = exponent - LOWEST_EXPONENT;
        let index = usize::try_from(shift / RADIX_BITS).expect("binary32 product exponent");
        let mut carry = digit * n(1 << (shift % RADIX_BITS));
        for slot in &mut self.0[index..] {
            if carry == Number::ZERO {
                break;
            }
            let total = *slot + carry;
            carry = (total / n(RADIX)).trunc();
            *slot = total - carry * n(RADIX);
        }
    }

    fn sign(&self) -> Number {
        self.0
            .iter()
            .rev()
            .copied()
            .find(|digit| *digit != Number::ZERO)
            .unwrap_or(Number::ZERO)
    }
}

fn exponent(value: Number) -> i32 {
    let [_, _, low, high] = value.to_bits().to_le_bytes();
    let word = (high << 1) | (low >> 7);
    i32::from(word.max(1)) - 150
}

fn significand(value: Number) -> [Number; 2] {
    let bits = value.to_bits();
    let implicit = u32::from(bits & 0x7f80_0000 != 0) << 23;
    let significand = (bits & 0x007f_ffff) | implicit;
    [significand & MASK, significand >> RADIX_BITS]
        .map(|digit| n(i32::try_from(digit).expect("12-bit significand digit")))
}
