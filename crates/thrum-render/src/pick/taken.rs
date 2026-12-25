//! A pick between its recording and its answer.

use super::{
    PickAsk, Picked, PickedThing, Thing,
    probe::{Bytes, Landing, Layer, Stored},
};
use crate::{extract::SourceTick, synthetic::RasterCamera};

/// Less of a pixel than this is not worth a word.
const LEAST: f32 = 0.02;

/// The solid things of a 3D frame, which a query each tells apart.
pub(crate) struct Solids {
    pub(crate) things: Vec<Thing>,
    /// Where the pixel's colour is read back.
    pub(crate) colour: Option<u64>,
    pub(crate) place: Option<Place>,
}

/// Where the solid surface's depth is read back, and the camera that saw it.
pub(crate) struct Place {
    pub(crate) depth: u64,
    pub(crate) clip: [f64; 2],
    pub(crate) camera: RasterCamera,
}

/// One pick on its way back from the GPU.
pub(crate) struct Taken {
    pub(crate) ask: PickAsk,
    pub(crate) source: SourceTick,
    pub(crate) submission: u64,
    pub(crate) extent: [u32; 2],
    /// Everything in front of the solid things, the front one first.
    pub(crate) layers: Vec<Layer>,
    pub(crate) solids: Option<Solids>,
    pub(crate) cut: bool,
    /// World to clip space of the whole picture, to say where the solid thing is on it.
    pub(crate) view_proj: Option<[[f32; 4]; 4]>,
    pub(crate) landing: Landing,
}

fn brightness([r, g, b]: [f32; 3]) -> f32 {
    (r + g + b).max(0.0)
}

impl Taken {
    /// Say what was there, from what came back.
    pub(crate) fn answer(&self, bytes: &Bytes) -> Picked {
        // How much of what is farther back still shows.
        let mut through = 1.0_f32;
        let mut things = Vec::new();
        for layer in &self.layers {
            let laid = bytes.laid(layer);
            let shows = through * laid.covers;
            let light = through * brightness(laid.colour);
            things.push((
                layer.painted,
                PickedThing {
                    thing: layer.thing.clone(),
                    covers: laid.covers,
                    shows,
                    light,
                    bounds: layer.bounds,
                },
            ));
            through *= 1.0 - laid.covers;
        }
        let mut at = None;
        if let Some(solids) = &self.solids {
            let last = (0..solids.things.len()).rfind(|&query| bytes.passed(query));
            let light = solids.colour.map_or(0.0, |colour| {
                let [r, g, b, _] = bytes.colour(colour, Stored::Half);
                brightness([r, g, b])
            });
            things.push((
                false,
                PickedThing {
                    thing: last.map_or(Thing::Sky, |query| solids.things[query].clone()),
                    covers: 1.0,
                    shows: through,
                    light: through * light,
                    bounds: None,
                },
            ));
            at = solids
                .place
                .as_ref()
                .filter(|_| last.is_some())
                .map(|place| (place, bytes.float(place.depth)))
                .filter(|&(_, depth)| depth > 0.0)
                .map(|(place, depth)| place.camera.surface(place.clip, depth).world);
        } else if through > LEAST {
            things.push((
                false,
                PickedThing {
                    thing: Thing::Sky,
                    covers: 1.0,
                    shows: through,
                    light: 0.0,
                    bounds: None,
                },
            ));
        }
        share_out(&mut things);
        Picked {
            ask: self.ask,
            source: self.source,
            submission: self.submission,
            extent: self.extent,
            things: things
                .into_iter()
                .map(|(_, thing)| thing)
                .filter(|thing| thing.shows > LEAST || thing.light > LEAST)
                .collect(),
            at,
            cut: self.cut,
        }
    }
}

/// Turn each thing's light into its share. What is painted over the picture is in the display's
/// light and the scene is in its own, so the scene shares what the paint leaves of the pixel.
fn share_out(things: &mut [(bool, PickedThing)]) {
    let painted: f32 = things
        .iter()
        .filter_map(|(painted, thing)| painted.then_some(thing.shows))
        .sum();
    let scene: f32 = things
        .iter()
        .filter_map(|(painted, thing)| (!painted).then_some(thing.light))
        .sum();
    for (is_painted, thing) in things {
        thing.light = if *is_painted {
            thing.shows
        } else if scene > 0.0 {
            thing.light / scene * (1.0 - painted).max(0.0)
        } else {
            0.0
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn thing(shows: f32, light: f32) -> PickedThing {
        PickedThing {
            thing: Thing::Sky,
            covers: shows,
            shows,
            light,
            bounds: None,
        }
    }

    #[test]
    fn paint_and_scene_share_one_pixel() {
        let mut things = vec![
            (true, thing(0.5, 7.0)),
            (false, thing(0.0, 3.0)),
            (false, thing(0.5, 1.0)),
        ];
        share_out(&mut things);
        let light: Vec<_> = things.iter().map(|(_, thing)| thing.light).collect();
        assert_eq!(light, [0.5, 0.375, 0.125]);
        let mut dark = vec![(false, thing(1.0, 0.0))];
        share_out(&mut dark);
        assert_eq!(dark[0].1.light, 0.0);
    }
}
