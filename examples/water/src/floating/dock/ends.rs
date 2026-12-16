//! A pair of sealed, raked end tanks. The same sections define the
//! displaced columns and the steel plate around them. The open well
//! between the tanks keeps vertical bulkheads for the liquid modes.
pub(in crate::floating) const LENGTH: f64 = 1.08;
pub(super) const TANKS_KG: f64 = 250.0;
pub(super) const COLUMNS: usize = 12;

/// Distance along the keel, half breadth, chine and sheer above the keel.
pub(in crate::floating) fn section(u: f64) -> [f64; 4] {
    [
        1.6 + LENGTH * u,
        0.8 * (1.0 - 0.18 * u - 0.79 * u * u),
        0.50 + 0.37 * u,
        0.814 + 0.153 * u * u,
    ]
}

#[derive(Clone, Copy)]
pub(super) struct Column {
    pub place: [f64; 2],
    pub bottom: f64,
    pub top: f64,
    pub area: f64,
}

// Three longitudinal Gauss stations integrate breadth times depth (a
// quartic) exactly under full immersion. Two athwartships integrate the
// roll moment of a sloping waterplane before a chine clips it.
pub(super) fn columns() -> [Column; COLUMNS] {
    let edge = 0.5 * 0.6_f64.sqrt();
    let stations = [
        (0.5 - edge, 5. / 18.),
        (0.5, 4. / 9.),
        (0.5 + edge, 5. / 18.),
    ];
    std::array::from_fn(|i| {
        let (u, w) = stations[i % 6 / 2];
        let [x, b, bottom, top] = section(u);
        let z = b / 3.0_f64.sqrt();
        Column {
            place: [if i < 6 { -x } else { x }, if i % 2 == 0 { -z } else { z }],
            bottom,
            top,
            area: w * LENGTH * b,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closed_ends_displace_their_drawn_volume_and_balance() {
        let mut volume = 0.;
        let mut moment = [0.; 2];
        for p in columns() {
            let v = p.area * (p.top - p.bottom);
            assert!(v > 0.);
            volume += v;
            for (m, x) in moment.iter_mut().zip(p.place) {
                *m += v * x;
            }
        }
        let mut reference = 0.;
        for i in 0..2048 {
            let [_, b, lo, hi] = section((f64::from(i) + 0.5) / 2048.);
            reference += 4. * b * (hi - lo) * LENGTH / 2048.;
        }
        assert!((volume - reference).abs() < 2e-8);
        assert!(moment.into_iter().all(|m| m.abs() < 1e-12));
        let full = super::super::EMPTY_KG
            + super::super::WATER_DENSITY * 3.0 * 1.4 * (super::super::SIDE - super::super::FLOOR);
        assert!(
            full > super::super::WATER_DENSITY
                * (super::super::WATERPLANE * super::super::SIDE + volume)
        );
    }
}
