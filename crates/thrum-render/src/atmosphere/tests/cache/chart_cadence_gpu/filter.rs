use super::*;

const CLEAR: [u16; 4] = [0, 0, 0, 0x3c00];
const CLOUDY: [u16; 4] = [0x5400, 0x5200, 0x5000, 0x3800];

fn device(name: &str) -> Option<(DeviceCapabilities, wgpu::Queue)> {
    let crate::test_device::Opened {
        gpu, device, queue, ..
    } = crate::test_device::open(
        name,
        Some(wgpu::Backend::Metal),
        crate::capabilities::DeviceProfile::Portable,
        &crate::capabilities::DeviceRestriction::default(),
    )?;
    crate::timestamp_permit::hold();
    Some((DeviceCapabilities::capture(&gpu.adapter, &device, 1), queue))
}

impl Probe<'_> {
    fn filter(&mut self, value: u32) {
        self.prepared
            .set_atmosphere_quality("atmosphere.reflection filter", value)
            .unwrap()
            .unwrap();
        self.prepared.commit_atmosphere_quality();
    }
}

fn texels(bytes: &[u8]) -> Vec<[f32; 4]> {
    bytes
        .as_chunks::<8>()
        .0
        .iter()
        .map(|texel| {
            let mut value = [0.0; 4];
            for (value, half) in value.iter_mut().zip(texel.as_chunks::<2>().0) {
                *value = half::f16::from_le_bytes(*half).to_f32();
            }
            value
        })
        .collect()
}

#[test]
fn filtered_chain_keeps_the_original_brightness_from_day_through_twilight() {
    let Some((caps, queue)) = device("Metal reflection filters") else {
        return;
    };
    pollster::block_on(async {
        for elevation in [40.0, 0.5, -8.0] {
            let air = sun(elevation, 90_000.0, [1.0, 0.92, 0.83]);
            let mut probe = Probe::new(&caps, &queue, air, false).await;
            let [chain, full, restored] = [0, 1, 1].map(|value| {
                probe.filter(value);
                probe.draw(air);
                probe.products()
            });
            assert!(full == restored, "the original filter returns unchanged");
            // Sky, diffuse and level 0 do not depend on the filter.
            assert!(chain[..3] == full[..3]);
            for level in 1..7 {
                let [chain, full] = [&chain, &full].map(|products| texels(&products[2 + level]));
                let count = full.len() as f32;
                for band in 0..3 {
                    let difference = chain
                        .iter()
                        .zip(&full)
                        .map(|(chain, full)| (chain[band] - full[band]).abs())
                        .sum::<f32>();
                    let light = full.iter().map(|texel| texel[band]).sum::<f32>();
                    println!(
                        "{elevation} level {level} band {band}: mean difference {:.4}",
                        difference / light
                    );
                    assert!(
                        difference < 0.05 * light,
                        "{elevation} level {level} band {band}: {} of {}",
                        difference / count,
                        light / count
                    );
                }
            }
        }
    });
}

#[test]
fn filtered_levels_hold_one_sky_and_its_encoding_through_a_spread_refresh() {
    let Some((caps, queue)) = device("Metal filtered spread refresh") else {
        return;
    };
    pollster::block_on(async {
        let mut spread = Probe::new(&caps, &queue, moving(0.0), true).await;
        spread.filter(0);
        spread.cadence(4);
        spread.overlay(CLEAR);
        spread.draw(moving(0.0));
        let mut control = Probe::new(&caps, &queue, moving(1.0), true).await;
        control.filter(0);
        control.overlay(CLEAR);
        control.draw(moving(1.0));
        let expected = control.products();
        // The cloud arrives after level 0 is written. The refresh finishes from the
        // clear sky it started with, and the next one brings the cloud to every level.
        spread.draw(moving(1.0));
        spread.overlay(CLOUDY);
        for step in 2..5 {
            spread.draw(moving(step as f32));
        }
        let products = spread.products();
        for level in 0..7 {
            assert!(
                products[2 + level] == expected[2 + level],
                "level {level} left its refresh's sky"
            );
        }
        for step in 5..9 {
            spread.draw(moving(step as f32));
        }
        let mut control = Probe::new(&caps, &queue, moving(5.0), true).await;
        control.filter(0);
        control.overlay(CLOUDY);
        control.draw(moving(5.0));
        let (actual, expected) = (spread.products(), control.products());
        for level in 0..7 {
            assert!(
                actual[2 + level] == expected[2 + level],
                "level {level} missed the cloud"
            );
        }
    });
}
