//! Questions about what is on the picture, from a tool and from the person at the screen.

use serde_json::{Value, json};

use super::Reply;
use crate::{
    Entity, Error, Result, TestGame,
    dev::{
        Pointed,
        pointing::{Asker, By, Mark},
    },
    game::play::hosted::pick::{entity_told, label},
};

impl TestGame {
    /// Say what a pixel is, what an entity is, or what the person points at.
    pub(super) fn ask_pixel(&mut self, id: u64, pointed: &Pointed) -> Result<Reply> {
        if !self.hosted {
            return Err(Error::invalid("pixel", "this game draws no picture"));
        }
        if let Some(entity) = &pointed.entity {
            if pointed.x.is_some() || pointed.y.is_some() {
                return Err(Error::invalid(
                    "pixel",
                    "give either an entity, or the x and y of a pixel",
                ));
            }
            return self.show_entity(entity, pointed.show).map(Reply::Now);
        }
        let link = self.dev_link.as_mut().expect("attached tool");
        let pixel = match [pointed.x, pointed.y] {
            [Some(x), Some(y)] => [x, y],
            [None, None] if pointed.show => {
                link.pointing.show(None);
                return Ok(Reply::Now(json!({"marked": false})));
            }
            [None, None] => return Ok(Reply::Now(self.person_points())),
            _ => return Err(Error::invalid("pixel", "give both x and y, or neither")),
        };
        let asker = Asker::Tool {
            id,
            show: pointed.show,
            light: pointed.parts,
        };
        if link.pointing.ask(pixel, asker) {
            Ok(Reply::Defer)
        } else {
            Err(Error::invalid(
                "pixel",
                "wait for the pixels already asked for",
            ))
        }
    }

    /// Whether a pixel's light can be explained now, or why it cannot.
    fn explains_light(&self) -> core::result::Result<(), &'static str> {
        #[cfg(target_os = "macos")]
        {
            let offscreen = self.dev_link.as_ref();
            let offscreen = offscreen.is_some_and(|link| link.offscreen_extent.is_some());
            if !self.is_3d() {
                Err("a 2D game's pixel has no scene light, exposure or depth")
            } else if !offscreen {
                Err("only a solo game started with target offscreen explains a pixel's light")
            } else if !self.authority.state.paused() {
                Err("pause the game first: light is explained while its clock is held")
            } else {
                Ok(())
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = self;
            Err("only a solo game started with target offscreen on a Mac explains a pixel's light")
        }
    }

    /// Have the person's pointer pick, and the subscription `id` hear what it finds.
    pub(super) fn watch_pointing(&mut self, id: u64) -> Result<Reply> {
        if !self.hosted {
            return Err(Error::invalid("pointing", "this game draws no picture"));
        }
        self.point(Some(id));
        Ok(Reply::Now(Value::Null))
    }

    /// End a subscription to what the person's pointer finds.
    pub(super) fn unwatch_pointing(&mut self, id: u64) {
        let link = self.dev_link.as_ref().expect("attached tool");
        if link.pointing.on() == Some(id) {
            self.point(None);
        }
    }

    fn show_entity(&mut self, name: &str, show: bool) -> Result<Value> {
        let (entity, _) = self.dev_entity(name)?;
        let told = entity_told(self, entity);
        let mark = show.then(|| Mark {
            things: Vec::new(),
            entity: Some(entity),
            label: label(&told),
            by: By::Agent,
            at: None,
            bounds: None,
            placed: false,
        });
        if show {
            let link = self.dev_link.as_mut().expect("attached tool");
            link.pointing.show(mark);
        }
        Ok(json!({"identity": {"known": true, "things": [told]}, "marked": show}))
    }

    /// What the person points at and chose, and whether the chosen thing is still there.
    fn person_points(&self) -> Value {
        let link = self.dev_link.as_ref().expect("attached tool");
        let mut read = link.pointing.read();
        if !link.pointing.has_pointed() {
            read["says"] =
                "nobody has pointed at anything yet. The person turns pointing on in the \
                            tools page, and then points or clicks in the game"
                    .into();
            return read;
        }
        let tick = self.runtime.tick();
        for which in ["chosen", "under_pointer"] {
            let answer = &mut read[which];
            let Some(then) = answer["tick"].as_u64() else {
                continue;
            };
            answer["ticks_ago"] = tick.saturating_sub(then).into();
            let id = answer["things"][0]["entity"].as_str();
            let entity = id
                .and_then(|id| u128::from_str_radix(id, 16).ok())
                .map(Entity);
            if entity.is_some_and(|entity| self.runtime.handle(entity.stable()).is_none()) {
                answer["things"][0]["gone"] = true.into();
            }
        }
        read
    }

    /// Have the person's pointer pick things, or play.
    ///
    /// `watcher` is the subscription that hears what it finds. The one before it is told that its
    /// turn is over.
    pub(in crate::game) fn point(&mut self, watcher: Option<u64>) {
        let Some(link) = &mut self.dev_link else {
            return;
        };
        if let Some(before) = link.pointing.on().filter(|_| link.pointing.on() != watcher) {
            link.send(&json!({"id": before, "event": "pointing", "on": false}));
            link.flush();
        }
        link.pointing.turn(watcher);
    }

    /// Whether the person's pointer picks things and does not play.
    pub(in crate::game) fn points(&self) -> bool {
        let link = self.dev_link.as_ref();
        link.is_some_and(|link| link.pointing.on().is_some())
    }

    /// Answer a tool, or have the light at the pixel explained first.
    pub(in crate::game) fn answer_pixel(
        &mut self,
        id: u64,
        pixel: [u32; 2],
        told: Result<Value>,
        light: Option<bool>,
    ) {
        let mut told = match told {
            Ok(told) => told,
            Err(error) => return self.dev_answer(id, Err(error)),
        };
        let link = self.dev_link.as_ref().expect("attached tool");
        if let (Some(tick), Some(pictured)) = (told["tick"].as_u64(), link.pictured)
            && tick > pictured
        {
            told["ticks_after_picture"] = (tick - pictured).into();
            told["note"] = "the game ran on after the last picture, and this is the pixel now. \
                            Pause it before the picture to ask about what you saw"
                .into();
        }
        told["says"] = says(&told).into();
        let extent = told.as_object_mut().and_then(|told| told.remove("extent"));
        let explains = light.map(|parts| self.explains_light().map(|()| parts));
        #[cfg(target_os = "macos")]
        if let Some(Ok(parts)) = explains
            && let Some(link) = &mut self.dev_link
            && link.pixel.is_none()
            && link.picture.is_none()
        {
            link.pixel = Some(crate::dev::PixelAsk {
                id,
                pixel,
                parts,
                identity: told,
            });
            return;
        }
        let mut answer = json!({"pixel": pixel, "extent": extent, "identity": told});
        if let Some(Err(reason)) = explains {
            answer["light"] = json!({"known": false, "reason": reason});
        }
        self.dev_answer(id, Ok(answer));
    }
}

/// The things at a pixel in one sentence, the front one first.
fn says(told: &Value) -> String {
    // What is hardly there, such as the edge of a shadow, is in the list and not in the sentence.
    let seen = |thing: &&Value| thing["shows"].as_f64().is_none_or(|shows| shows >= 0.1);
    let things = told["things"].as_array().map_or(&[][..], Vec::as_slice);
    let things: Vec<&Value> = things.iter().filter(seen).collect();
    let Some((front, behind)) = things.split_first() else {
        return "Nothing was drawn here.".to_owned();
    };
    let mut said = one(front);
    for (index, thing) in behind.iter().take(3).enumerate() {
        said.push_str(if index == 0 {
            ", in front of "
        } else {
            ", then "
        });
        said.push_str(&one(thing));
    }
    if behind.len() > 3 {
        said.push_str(" and more");
    }
    said.push('.');
    said
}

fn one(thing: &Value) -> String {
    let word = |key: &str| thing[key].as_str();
    let kind = word("kind").unwrap_or("thing");
    let name = ["prefab", "asset", "text", "shape", "what", "system"];
    let mut said = match name.iter().find_map(|key| word(key)) {
        Some(name) => format!("{kind} {name}"),
        None => kind.to_owned(),
    };
    if let Some(soil) = word("soil") {
        said = format!("{said} of {soil}");
    }
    if let (Some(file), Some(line)) = (
        thing["made"]["file"].as_str(),
        thing["made"]["line"].as_u64(),
    ) {
        said = format!("{said}, made at {file}:{line}");
        if thing["made"]["before_reload"] == true {
            said.push_str(" before the last reload");
        }
    }
    said
}
