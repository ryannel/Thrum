//! Print the V1 game's Sun direction at each step of the exit terrain check.

use std::io::{self, Write};

use thrum_fixtures::mixed_field::day_cycle::DayCycle;

fn main() -> io::Result<()> {
    let mut output = io::stdout().lock();
    for step in 1720_u16..=1790 {
        let phase = DayCycle::offset_for_time(0, f32::from(step) / 2400.0).expect("dusk hour");
        let [x, y, z] = DayCycle::sample(0, 0.0, phase).toward_sun;
        writeln!(
            output,
            "{step} {} {} {}",
            f64::from(x),
            f64::from(y),
            f64::from(z)
        )?;
    }
    Ok(())
}
