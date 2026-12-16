//! The replay and manual actions feed the same persistent openings.
use super::{Dock, Error, SIDE};
use thrum_app::sky::{Controls, Display};

#[derive(Clone, Copy)]
pub(super) struct Command {
    pub(super) demo: bool,
    pub(super) reset: bool,
    pub(super) angle: f32,
    pub(super) sill: f64,
    pub(super) inspect: f32,
    fill: bool,
    manual: u8,
}

fn prefix(count: usize) -> u8 {
    (1 << count) - 1
}

impl Command {
    pub(super) fn forcing(self, boat: bool, time: f64) -> (bool, u8) {
        let count = if !self.demo {
            0
        } else if boat {
            [1.0, 2.85, 4.5].into_iter().filter(|&t| time >= t).count()
        } else {
            usize::from(time >= 3.45)
        };
        (
            !boat && (self.fill || self.demo && time < 2.85),
            self.manual | prefix(count),
        )
    }
}

pub(super) fn actions(
    panel: &mut Controls,
    boat: bool,
) -> Result<impl Fn(&Controls) -> Command + use<>, Box<dyn Error>> {
    let auto = panel.toggle("dock.demo", "Play sequence", true)?;
    let fill = (!boat)
        .then(|| panel.toggle("dock.fill", "Fill barrel", false))
        .transpose()?;
    let height = (!boat)
        .then(|| {
            panel
                .slider("dock.sill", "Hole height (m)", 0.08..=0.78)
                .default(0.32)
                .step(0.01)
                .add()
        })
        .transpose()?;
    let hits = panel
        .slider(
            "dock.hits",
            "Punctures in order",
            0.0..=if boat { 3.0 } else { 1.0 },
        )
        .step(1.0)
        .default(0.0)
        .add()?;
    let reset = panel.toggle("dock.reset", "Reset while held", false)?;
    let orbit = panel
        .slider("dock.angle", "Orbit", -180.0..=180.0)
        .default(0.0)
        .add()?;
    let plates = if boat {
        [
            Some(panel.toggle("dock.aft", "Pierce aft plate", false)?),
            Some(panel.toggle("dock.forward", "Pierce forward plate", false)?),
            Some(panel.toggle("dock.middle", "Pierce middle plate", false)?),
        ]
    } else {
        [
            Some(panel.toggle("dock.puncture", "Pierce stave", false)?),
            None,
            None,
        ]
    };
    let inspect = panel
        .slider("dock.inspect", "Look inside", 0.0..=1.0)
        .default(0.0)
        .add()?;
    panel.set_edit_resolver(move |panel, _| {
        if panel.is_on(reset) {
            for toggle in plates.into_iter().chain([fill]).flatten() {
                panel.set_flag(toggle, false);
            }
            panel.set(hits, 0.).expect("intact");
        }
    });
    Ok(move |values: &Controls| {
        let n = values.get(hits);
        let count = usize::from(n >= 1.0) + usize::from(n >= 2.0) + usize::from(n >= 3.0);
        let mut manual = prefix(count);
        for (i, key) in plates.iter().enumerate() {
            if key.is_some_and(|handle| values.is_on(handle)) {
                manual |= 1 << i;
            }
        }
        Command {
            demo: values.is_on(auto),
            fill: fill.is_some_and(|id| values.is_on(id)),
            manual,
            reset: values.is_on(reset),
            sill: height.map_or(0.32, |id| f64::from(values.get(id))),
            angle: values.get(orbit).to_radians(),
            inspect: values.get(inspect),
        }
    })
}

pub(super) fn gauges(
    panel: &mut Controls,
    boat: bool,
) -> Result<impl FnMut(&mut Controls, &Dock) + use<>, Box<dyn Error>> {
    let volume = panel.readout("dock.volume", "Stored water", Display::plain(1, " L"))?;
    let depth = panel.readout("dock.depth", "Water depth", Display::plain(3, " m"))?;
    let net = panel.readout("dock.flow", "Net flow in", Display::plain(1, " L/s"))?;
    let count = panel.readout("dock.holes", "Open holes", Display::plain(0, ""))?;
    let observation = if boat {
        panel.readout("dock.keel", "Clearance below keel", Display::plain(3, " m"))?
    } else {
        panel.readout("dock.airborne", "Falling from tap", Display::plain(2, " L"))?
    };
    let vertical = boat
        .then(|| panel.readout("dock.heave", "Vertical speed", Display::plain(3, " m/s")))
        .transpose()?;
    let gauge = if boat {
        panel.readout(
            "dock.freeboard",
            "Freeboard at centre",
            Display::plain(3, " m"),
        )?
    } else {
        panel.readout("dock.outlet", "Outlet height", Display::plain(3, " m"))?
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "metre and litre readouts for bounded vessels"
    )]
    Ok(move |panel: &mut Controls, d: &Dock| {
        let s = d.current;
        let dt = s.time - d.previous.time;
        let litres = d.liquid.volume_m3() * 1000.0;
        let flow = if dt > 0.0 { d.net_litres / dt } else { 0.0 };
        if let (Some(bed), Some(heave)) = (d.ground, vertical) {
            panel.show(observation, bed.clearance(s) as f32);
            panel.show(heave, d.velocity as f32);
        } else if let Some(barrel) = &d.barrel {
            panel.show(observation, (1000. * barrel.airborne()) as f32);
        }
        panel.show(volume, litres as f32);
        panel.show(depth, s.depth as f32);
        panel.show(net, flow as f32);
        panel.show(count, s.breached.count_ones() as f32);
        panel.show(
            gauge,
            if boat {
                s.bottom + SIDE - s.sea
            } else {
                s.sill
            } as f32,
        );
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use thrum_app::sky::Value;
    fn edit(panel: &mut Controls, id: &str, value: Value) {
        panel.edit_value(panel.lookup(id).unwrap(), value).unwrap();
    }
    #[test]
    fn opening_the_middle_plate_does_not_open_the_first_two() {
        let mut panel = Controls::new();
        let read = actions(&mut panel, true).unwrap();
        let mut gauges = gauges(&mut panel, true).unwrap();
        let mut dock = Dock::new(true);
        assert_eq!(read(&panel).forcing(true, 2.1), (false, 1));
        assert_eq!(read(&panel).forcing(true, 5.1), (false, 7));
        edit(&mut panel, "dock.demo", Value::Flag(false));
        edit(&mut panel, "dock.middle", Value::Flag(true));
        for tick in 0..3 {
            let (fill, mask) = read(&panel).forcing(true, 6.0);
            dock.step(1. / 60., &[0.; super::super::contact::N], fill, mask, 0.32);
            gauges(&mut panel, &dock);
            assert!(dock.current.open(2));
            assert_eq!(dock.current.breached, if tick == 2 { 0b110 } else { 0b100 });
            assert!(dock.current.speeds[2] > 0.0 && dock.current.speeds[0] == 0.0);
            let Value::Number(v) = panel.value(panel.lookup("dock.volume").unwrap()) else {
                panic!("volume")
            };
            assert!((f64::from(*v) - 1000. * dock.liquid.volume_m3()).abs() < 1e-4);
            edit(&mut panel, "dock.middle", Value::Flag(false));
            if tick == 1 {
                edit(&mut panel, "dock.forward", Value::Flag(true));
            }
        }
        edit(&mut panel, "dock.reset", Value::Flag(true));
        edit(&mut panel, "dock.reset", Value::Flag(false));
        assert_eq!(read(&panel).forcing(true, 7.0), (false, 0));
    }

    #[test]
    fn manual_barrel_resets_supply_and_opening_but_keeps_the_aim() {
        let mut panel = Controls::new();
        let read = actions(&mut panel, false).unwrap();
        assert_eq!(read(&panel).forcing(false, 0.2), (true, 0));
        edit(&mut panel, "dock.demo", Value::Flag(false));
        edit(&mut panel, "dock.fill", Value::Flag(true));
        panel
            .edit_display(panel.lookup("dock.sill").unwrap(), 0.68)
            .unwrap();
        edit(&mut panel, "dock.puncture", Value::Flag(true));
        assert_eq!(read(&panel).forcing(false, 1.0), (true, 1));
        edit(&mut panel, "dock.reset", Value::Flag(true));
        edit(&mut panel, "dock.reset", Value::Flag(false));
        assert_eq!(read(&panel).forcing(false, 8.0), (false, 0));
        assert!((read(&panel).sill - 0.68).abs() < 1e-5);
    }
}
