//! How the picture has the figures, for the tools: each one's clips and feet, and the steps that
//! went wrong lately.
use serde_json::{Value, json};

use super::TestGame;
use crate::{Entity, Error, Figure, FigureLook, FootLook, Result};

/// The most figures one answer tells of.
const MOST: usize = 50;

impl TestGame {
    /// One figure or every figure as the last picture had it, and the `worst` steps of late.
    pub(super) fn dev_figure(&self, entity: Option<&str>, worst: usize) -> Result<Value> {
        let one = entity.map(|id| self.dev_entity(id)).transpose()?;
        let one = one.map(|(who, _)| who);
        if let (Some(id), Some(who)) = (entity, one)
            && self.get::<Figure>(who).is_err()
        {
            return Err(Error::invalid(
                id,
                "it has no Figure. Leave `entity` out for everybody who has",
            ));
        }
        let names = self.dev_names(&self.runtime.read());
        let name = |who: Entity| names.get(&who).cloned().unwrap_or_default();
        let everybody = names
            .keys()
            .copied()
            .filter(|&who| self.get::<Figure>(who).is_ok());
        let mut all: Vec<Entity> = everybody
            .filter(|&who| one.is_none_or(|one| one == who))
            .collect();
        all.sort_unstable();
        let of = all.len();
        all.truncate(MOST);
        let figures = all.into_iter().map(|who| {
            let mut row = json!({"entity": format!("{:032x}", who.0), "name": name(who)});
            match self.screen.figures.look(who) {
                Some(look) => row["picture"] = picture(&look),
                None => row["picture"] = Value::Null,
            }
            row
        });
        let mut reply = json!({"tick": self.committed_tick(), "figures": figures.collect::<Vec<_>>(), "of": of});
        #[cfg(not(feature = "play"))]
        let _ = worst;
        #[cfg(feature = "play")]
        if worst > 0 {
            let steps = self.screen.figures.worst(one, worst.min(MOST));
            let steps = steps.into_iter().map(|step| {
                let entity = format!("{:032x}", step.who.0);
                json!({
                    "entity": entity, "name": name(step.who), "foot": step.foot,
                    "clip": step.clip, "act": step.act,
                    "from": step.ticks[0], "to": step.ticks[1],
                    "slide": {"metres": round(step.slide.by), "tick": step.slide.at},
                    "gap": {"metres": round(step.gap.by), "tick": step.gap.at},
                })
            });
            reply["worst"] = steps.collect();
        }
        Ok(reply)
    }
}

fn picture(look: &FigureLook) -> Value {
    let foot = |foot: &FootLook| {
        json!({
            "planted": foot.planted, "place": foot.place.map(round),
            "slide": round(foot.slide), "gap": round(foot.gap),
        })
    };
    json!({
        "clip": look.clip, "act": look.act, "speed": round(look.speed),
        "facing": look.facing.map(round), "in_air": look.in_air,
        "feet": look.feet.iter().map(foot).collect::<Vec<_>>(),
    })
}

/// Millimetres are enough to read.
fn round(metres: f32) -> f64 {
    (f64::from(metres) * 1_000.0).round() / 1_000.0
}
