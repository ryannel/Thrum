//! Standalone authoring probe. Compile with rustc, without a game or GPU build.

#[allow(dead_code)]
#[path = "../../../../crates/thrum-fixtures/src/mixed_field/day_cycle.rs"]
mod day_cycle;
#[allow(dead_code)]
#[path = "../../../../crates/thrum-render/src/shader_constants.rs"]
mod shader_constants;

fn main() {
    println!("{}", f64::from(shader_constants::SUN_ANGULAR_RADIUS));
    for hour in 1720..=1790 {
        let phase = day_cycle::DayCycle::offset_for_time(0, hour as f32 / 2400.0).unwrap();
        let [x, y, z] = day_cycle::DayCycle::sample(0, 0.0, phase).toward_sun;
        println!("{hour} {} {} {}", f64::from(x), f64::from(y), f64::from(z));
    }
}
