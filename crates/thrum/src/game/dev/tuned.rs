//! The sky, the camera and the look of the running scene as sliders, and where the source says what
//! somebody tunes.
//!
//! A value that is set here stands until its scene is left for good: the scene that starts again and
//! the next build of the game have it too. The tool lets go of it once the source says it.

use std::any::TypeId;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::TestGame;
use crate::{
    Camera3d, Error, Look, Result, Sky, dev::SceneValue, frame::ScreenState, made::Made,
    runtime::collect_entities, scene::Program, settings::Panel,
};

/// One number of a scene that a slider turns.
struct Dial {
    field: &'static str,
    label: &'static str,
    range: [f32; 2],
    step: f32,
    unit: &'static str,
    of: Of,
}

/// Where the number is held, and how it is read and set there.
#[derive(Clone, Copy)]
enum Of {
    Sky(fn(&mut Sky) -> &mut f32),
    Camera(fn(&mut Camera3d) -> &mut f32),
    Exposure,
}

impl Of {
    /// The type that a frame function takes from its screen to set it too.
    fn on_screen(self) -> TypeId {
        match self {
            Self::Sky(_) => TypeId::of::<Sky>(),
            Self::Camera(_) => TypeId::of::<Camera3d>(),
            Self::Exposure => TypeId::of::<Look>(),
        }
    }
}

const DIALS: [Dial; 11] = [
    Dial {
        field: "sun_height",
        label: "Sun's height",
        range: [-30.0, 90.0],
        step: 0.5,
        unit: "°",
        of: Of::Sky(|sky| &mut sky.sun_height),
    },
    Dial {
        field: "sun_bearing",
        label: "Sun's bearing",
        range: [0.0, 360.0],
        step: 1.0,
        unit: "°",
        of: Of::Sky(|sky| &mut sky.sun_bearing),
    },
    Dial {
        field: "haze",
        label: "Haze",
        range: [0.0, 1.0],
        step: 0.01,
        unit: "",
        of: Of::Sky(|sky| &mut sky.haze),
    },
    Dial {
        field: "moon",
        label: "Moon",
        range: [0.0, 1.0],
        step: 0.05,
        unit: "",
        of: Of::Sky(|sky| &mut sky.moon),
    },
    Dial {
        field: "exposure",
        label: "Exposure",
        range: [-8.0, 8.0],
        step: 0.1,
        unit: "stops",
        of: Of::Exposure,
    },
    Dial {
        field: "distance",
        label: "Camera's distance",
        range: [0.0, 60.0],
        step: 0.1,
        unit: "m",
        of: Of::Camera(|camera| &mut camera.distance),
    },
    Dial {
        field: "height",
        label: "Camera's height",
        range: [-10.0, 30.0],
        step: 0.1,
        unit: "m",
        of: Of::Camera(|camera| &mut camera.height),
    },
    Dial {
        field: "pitch",
        label: "Camera's pitch",
        range: [-90.0, 90.0],
        step: 0.5,
        unit: "°",
        of: Of::Camera(|camera| &mut camera.pitch),
    },
    Dial {
        field: "yaw",
        label: "Camera's yaw",
        range: [-180.0, 180.0],
        step: 1.0,
        unit: "°",
        of: Of::Camera(|camera| &mut camera.yaw),
    },
    Dial {
        field: "fov",
        label: "Field of view",
        range: [10.0, 120.0],
        step: 1.0,
        unit: "°",
        of: Of::Camera(|camera| &mut camera.fov),
    },
    Dial {
        field: "roll",
        label: "Camera's roll",
        range: [-180.0, 180.0],
        step: 1.0,
        unit: "°",
        of: Of::Camera(|camera| &mut camera.roll),
    },
];

/// What was set by hand in the scenes of this game, which the next build of it takes over.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(in crate::game) struct Tuned(Vec<Turned>);

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Turned {
    /// By its name, since the next build may have another scene before it.
    scene: String,
    key: String,
    value: f32,
    /// What the scene itself has there, where that is known. It may lie outside what a slider usually
    /// needs, and the way back to it stays open.
    own: Option<f32>,
}

impl Tuned {
    pub(in crate::game) const NONE: Self = Self(Vec::new());

    pub(in crate::game) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Give a scene that has just started what was set in it by hand.
    pub(in crate::game) fn again(
        &mut self,
        program: &Program,
        scene: usize,
        screen: &mut ScreenState,
        look: &mut Look,
    ) {
        let scene = program.scene_label(scene);
        for turned in &mut self.0 {
            if let Some(dial) = DIALS.iter().find(|dial| dial.key() == turned.key)
                && (turned.scene == scene || matches!(dial.of, Of::Exposure))
            {
                // The scene has just said its sky and camera. The look is the game's, and stays turned.
                if !matches!(dial.of, Of::Exposure) {
                    turned.own = dial.read(screen, look);
                }
                dial.turn(screen, look, turned.value);
            }
        }
    }

    fn of(&self, dial: &Dial, scene: &str) -> Option<&Turned> {
        let key = dial.key();
        let mut held = self.0.iter();
        held.find(|turned| turned.key == key && turned.scene == scene)
    }
}

/// The lines that say how a scene is seen.
#[derive(Clone, Copy, Default)]
pub(crate) struct Lines {
    pub(crate) sky: Made,
    pub(crate) camera: Made,
}

impl Dial {
    /// The name that a tool has for it.
    fn key(&self) -> String {
        let group = match self.of {
            Of::Sky(_) => "sky",
            Of::Camera(_) => "camera",
            Of::Exposure => "look",
        };
        format!("{group}.{}", self.field)
    }

    /// How far it goes: as far as somebody usually needs, and to what the game itself chose.
    fn reach(&self, own: Option<f32>) -> [f32; 2] {
        let [low, high] = self.range;
        own.map_or([low, high], |own| [low.min(own), high.max(own)])
    }

    fn read(&self, screen: &ScreenState, look: &Look) -> Option<f32> {
        match self.of {
            Of::Sky(at) => screen.value::<Sky>().map(|mut sky| *at(&mut sky)),
            Of::Camera(at) => {
                let camera = screen.value::<Camera3d>();
                camera.map(|mut camera| *at(&mut camera))
            }
            Of::Exposure => Some(look.exposure),
        }
    }

    fn turn(&self, screen: &mut ScreenState, look: &mut Look, value: f32) {
        match self.of {
            Of::Sky(at) => {
                if let Some(mut sky) = screen.value::<Sky>() {
                    *at(&mut sky) = value;
                    screen.set_value(sky);
                }
            }
            Of::Camera(at) => {
                if let Some(mut camera) = screen.value::<Camera3d>() {
                    *at(&mut camera) = value;
                    screen.set_value(camera);
                }
            }
            Of::Exposure => look.exposure = value,
        }
    }
}

impl TestGame {
    /// Every number of the running 3D scene that can be tuned, with its range, and the frame
    /// functions that may set it as well.
    pub(super) fn dev_scene_values(&self) -> Result<Value> {
        if !self.is_3d() {
            return Ok(json!({"scene": self.dev_scene_name(), "controls": []}));
        }
        let mut panel = Panel::default();
        let mut names = Vec::new();
        for dial in &DIALS {
            let Some(value) = dial.read(&self.screen, &self.look) else {
                continue;
            };
            let turned = self.tuned.of(dial, self.dev_scene_name());
            let [low, high] = dial.reach(turned.map_or(Some(value), |turned| turned.own));
            // A frame function may have set it further still.
            let range = low.min(value)..=high.max(value);
            panel.slider(&dial.key(), dial.label, range, value, dial.step, dial.unit)?;
            names.push(dial);
        }
        let mut document: Value = serde_json::from_str(&panel.controls.describe_json())
            .map_err(|error| Error::invalid("scene values", error.to_string()))?;
        document["scene"] = self.dev_scene_name().into();
        let setters = &self.views[self.authority.state.scene].setters;
        let rows = document["controls"].as_array_mut().into_iter().flatten();
        for (row, dial) in rows.zip(names) {
            row["owner"] = "scene".into();
            row["editable"] = true.into();
            let by = setters
                .iter()
                .filter(|(kind, _)| *kind == dial.of.on_screen());
            let by: Vec<_> = by.map(|(_, name)| *name).collect();
            if !by.is_empty() {
                row["set_by"] = json!(by);
            }
        }
        Ok(document)
    }

    fn dev_scene_name(&self) -> &str {
        self.authority
            .program
            .scene_label(self.authority.state.scene)
    }

    /// Set one of them, and hold it for as long as the tool says. Another scene than the running one
    /// has it when it is entered. One outside its range moves to the end, as a setting does.
    pub(super) fn dev_set_scene_value(&mut self, set: SceneValue) -> Result<Value> {
        let SceneValue {
            key,
            value,
            scene,
            hold,
        } = set;
        let running = self.dev_scene_name().to_owned();
        let runs = scene.as_ref().is_none_or(|scene| *scene == running);
        let scene = scene.unwrap_or(running);
        let dial = DIALS.iter().find(|dial| dial.key() == key);
        let has =
            |dial: &&Dial| self.is_3d() && (!runs || dial.read(&self.screen, &self.look).is_some());
        let dial = dial.filter(has);
        let dial = dial.ok_or_else(|| {
            let known: Vec<_> = DIALS.iter().map(Dial::key).collect();
            crate::error::unknown_name("scene value", &key, known.iter().map(String::as_str))
        })?;
        if !value.is_finite() {
            return Err(Error::invalid(key, "expected a number"));
        }
        let own = match self.tuned.of(dial, &scene) {
            Some(turned) => turned.own,
            None if runs => dial.read(&self.screen, &self.look),
            None => None,
        };
        let [low, high] = dial.reach(own);
        let value = value.clamp(low, high);
        let held = &mut self.tuned.0;
        held.retain(|turned| turned.key != key || turned.scene != scene);
        if hold {
            held.push(Turned {
                scene,
                key: key.clone(),
                value,
                own,
            });
        }
        if runs || matches!(dial.of, Of::Exposure) {
            dial.turn(&mut self.screen, &mut self.look, value);
        }
        Ok(json!({"key": key, "value": value}))
    }

    /// The line that made an entity, with how many others came from it and from the same prefab, or
    /// the lines that say how the running scene is seen.
    pub(super) fn dev_made(&self, entity: Option<&str>) -> Result<Value> {
        let line = |made: Made| made.json();
        let Some(id) = entity else {
            let lines = self.views[self.authority.state.scene].lines;
            return Ok(json!({
                "sky": line(lines.sky), "camera": line(lines.camera), "look": line(self.look_made),
            }));
        };
        let (entity, handle) = self.dev_entity(id)?;
        let world = self.runtime.read();
        let mut live = Vec::new();
        collect_entities(&world, &mut live);
        let pool = self.candidate.edit_pool.lock();
        let makers = &pool.expect("structural edit pool").makers;
        let made = makers.of(entity);
        let of_line = live
            .iter()
            .filter(|(other, _)| makers.of(*other).line() == made.line());
        let prefab = self.dev_origin(&world, handle);
        let of_prefab = live
            .iter()
            .filter(|(_, other)| prefab.is_some() && self.dev_origin(&world, *other) == prefab);
        let mut keys = self.authority.program.prefabs.keys_and_names();
        let name = keys
            .find(|(key, _)| Some(*key) == prefab)
            .map(|(_, name)| name);
        Ok(json!({
            "made": line(made),
            "of_line": made.line().map_or(0, |_| of_line.count()),
            "prefab": name,
            "of_prefab": of_prefab.count(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::{TestGame, dev::SceneValue, prelude::*};

    fn hill() -> Game {
        Game::new("Hill").scene(|scene: &mut Scene| {
            scene.camera(Camera3d::default().distance(8.0));
            scene.sky(Sky::clear().sun(16.0, 118.0));
            scene.on_enter(|mut entities: Entities<'_>| {
                for at in 0..3 {
                    entities.spawn((Transform3d::at(at, 0, 0),));
                }
            });
        })
    }

    /// The next build of the game, as a save starts it.
    fn next(game: &mut TestGame) -> Result<TestGame> {
        let handoff = game.take_code_handoff()?;
        let words = serde_json::to_string(&handoff).expect("words");
        let (mut next, kept, why, ..) = hill().__start_for_reload(&words)?;
        assert!(kept, "{why:?}");
        next.draw(1.0 / 60.0)?;
        Ok(next)
    }

    fn turned(hold: bool) -> SceneValue {
        SceneValue {
            key: "sky.sun_height".into(),
            value: 30.0,
            scene: None,
            hold,
        }
    }

    fn height(game: &TestGame) -> Result<f64> {
        let told = game.dev_scene_values()?;
        let rows = told["controls"].as_array().expect("controls");
        let row = rows.iter().find(|row| row["key"] == "sky.sun_height");
        Ok(row.expect("a sky")["value"].as_f64().expect("a number"))
    }

    #[test]
    fn a_scene_keeps_what_was_tuned_until_the_tool_lets_go() -> Result {
        let mut game = hill().test()?;
        game.draw(1.0 / 60.0)?;
        assert_eq!(height(&game)?, 16.0);
        game.dev_set_scene_value(turned(true))?;
        assert_eq!(height(&game)?, 30.0);
        let mut game = next(&mut game)?;
        assert_eq!(height(&game)?, 30.0, "the next build has it too");
        game.dev_set_scene_value(turned(false))?;
        let mut game = next(&mut game)?;
        assert_eq!(height(&game)?, 16.0, "the source says it from here");

        let made = game.dev_made(None)?;
        assert_eq!(made["sky"]["file"], file!());
        let entity = game.run(|all: Query<'_, Entity>| all.iter().next().expect("one"))?;
        let made = game.dev_made(Some(&format!("{:032x}", entity.0)))?;
        assert_eq!(made["of_line"], json!(3), "{made}");
        assert_eq!(made["made"]["before_reload"], json!(true), "{made}");
        Ok(())
    }

    #[test]
    fn a_value_outside_its_range_moves_to_the_end_and_the_way_back_stays_open() -> Result {
        let far = Game::new("Far").scene(|scene: &mut Scene| {
            scene.camera(Camera3d::default().distance(80.0));
        });
        let mut game = far.test()?;
        game.draw(1.0 / 60.0)?;
        let mut set = |key: &str, value: f32| {
            let told = game.dev_set_scene_value(SceneValue {
                key: key.into(),
                value,
                scene: None,
                hold: true,
            })?;
            Ok::<_, Error>(told["value"].as_f64().expect("a number"))
        };
        assert_eq!(set("look.exposure", 40.0)?, 8.0);
        assert_eq!(set("camera.fov", 0.0)?, 10.0);
        assert_eq!(set("sky.sun_height", 1e30)?, 90.0);
        assert_eq!(set("sky.haze", -3.0)?, 0.0);
        // The scene stands farther off than its slider goes, and can again.
        assert_eq!(set("camera.distance", 30.0)?, 30.0);
        assert_eq!(set("camera.distance", 200.0)?, 80.0);
        assert!(set("camera.distance", f32::NAN).is_err());
        Ok(())
    }
}
