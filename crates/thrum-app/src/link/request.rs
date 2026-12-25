//! What an engine scene is asked, and what it says it cannot answer.

use serde::Deserialize;
use serde_json::{Map, Value};

use super::Refused;

/// The requests of the link that an engine scene answers.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "request", rename_all = "snake_case")]
pub(super) enum Request {
    Status,
    Settings,
    SetSetting {
        key: String,
        value: Value,
    },
    Pause,
    Resume,
    Step {
        ticks: u32,
    },
    Picture {
        /// Ticks to step before the frame the picture shows.
        #[serde(default)]
        step: u32,
        /// The newest generation of the scene's cooked store, which the picture has to show.
        #[serde(default)]
        published: Option<u64>,
    },
    FrameCosts {
        #[serde(default)]
        operation: Operation,
        /// Whether armed pictures ask for GPU timestamps.
        #[serde(default = "yes")]
        gpu: bool,
        #[serde(default)]
        session: Option<u64>,
        #[serde(default)]
        submission: Option<u64>,
    },
    Pixel {
        x: u32,
        y: u32,
        /// Explain its light as well, and with true draw the scene without one part at a time.
        #[serde(default)]
        parts: Option<bool>,
        #[serde(default)]
        published: Option<u64>,
    },
    /// Take every saved file and say which the scene refused.
    Saves {
        #[serde(default)]
        published: Option<u64>,
    },
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Operation {
    Start,
    Stop,
    #[default]
    Read,
}

fn yes() -> bool {
    true
}

const NO_WORLD: &str = "an engine scene has no entities, components or resources: its picture \
                        follows its settings and its clock. Use `settings`, `time` and `picture`";
const NO_HISTORY: &str = "an engine scene keeps no past to go back to. Stop it and start it again, \
                          then step to the tick you want";
const NO_PLAYER: &str = "an engine scene has no player to press anything. Change its settings";
const NO_POINTER: &str = "an engine scene has no person's pointer, no entities and no marks in its \
                          window. Give the x and y of a pixel";
const NO_MATCH: &str = "an engine scene is not a match";

/// Why a scene has no answer to a request that a game does.
fn unanswered(request: &str) -> Option<&'static str> {
    Some(match request {
        "catalog" | "census" | "entities" | "entity" | "resource" | "set_component"
        | "set_resource" | "spawn" | "despawn" | "watch_entity" | "watch_profile" | "stop" => {
            NO_WORLD
        }
        "mark" | "rewind" => NO_HISTORY,
        "input" | "screen" => NO_PLAYER,
        "network" | "set_network" => NO_MATCH,
        _ if request.starts_with("trace_") => NO_HISTORY,
        _ => return None,
    })
}

impl Request {
    pub(super) fn read(fields: Map<String, Value>) -> Result<Self, Refused> {
        let request = fields.get("request").and_then(Value::as_str);
        let points = request == Some("pixel")
            && (!(fields.contains_key("x") && fields.contains_key("y"))
                || fields.contains_key("entity")
                || fields.get("show") == Some(&Value::Bool(true)));
        let reason = if points {
            Some(NO_POINTER)
        } else {
            request.and_then(unanswered)
        };
        if let Some(reason) = reason {
            return Err(Refused::new("not-in-a-scene", reason));
        }
        Self::deserialize(Value::Object(fields)).map_err(|error| {
            Refused::new("invalid-request", format!("invalid dev request: {error}"))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Operation, Request};
    use serde_json::{Value, json};

    fn read(request: Value) -> Result<Request, (&'static str, String)> {
        let Value::Object(fields) = request else {
            panic!("a request is an object");
        };
        Request::read(fields).map_err(|refused| (refused.code, refused.message))
    }

    #[test]
    fn a_scene_reads_the_requests_it_answers() {
        assert_eq!(read(json!({"request": "status"})), Ok(Request::Status));
        assert_eq!(
            read(json!({"request": "picture"})),
            Ok(Request::Picture {
                step: 0,
                published: None,
            })
        );
        assert_eq!(
            read(json!({"request": "set_setting", "key": "sun.elevation", "value": 8})),
            Ok(Request::SetSetting {
                key: "sun.elevation".into(),
                value: json!(8),
            })
        );
        assert_eq!(
            read(json!({"request": "frame_costs", "session": 1, "submission": 4})),
            Ok(Request::FrameCosts {
                operation: Operation::Read,
                gpu: true,
                session: Some(1),
                submission: Some(4),
            })
        );
        assert_eq!(
            read(json!({"request": "pixel", "x": 3, "y": 4, "parts": false, "published": 7})),
            Ok(Request::Pixel {
                x: 3,
                y: 4,
                parts: Some(false),
                published: Some(7),
            })
        );
    }

    #[test]
    fn what_a_scene_cannot_answer_says_why() {
        for (request, reason) in [
            ("entities", "no entities"),
            ("set_resource", "no entities"),
            ("rewind", "keeps no past"),
            ("trace_range", "keeps no past"),
            ("input", "no player"),
            ("network", "not a match"),
        ] {
            let (code, message) = read(json!({"request": request})).unwrap_err();
            assert_eq!(code, "not-in-a-scene", "{request}");
            assert!(message.contains(reason), "{request}: {message}");
        }
        // It has nobody who points, and takes no mark for a person to see.
        for pixel in [
            json!({"request": "pixel"}),
            json!({"request": "pixel", "x": 3}),
            json!({"request": "pixel", "entity": "1f"}),
            json!({"request": "pixel", "x": 3, "y": 4, "show": true}),
        ] {
            let (code, message) = read(pixel).unwrap_err();
            assert_eq!(code, "not-in-a-scene");
            assert!(message.contains("Give the x and y"), "{message}");
        }
        let (code, message) = read(json!({"request": "step"})).unwrap_err();
        assert_eq!(code, "invalid-request");
        assert!(message.contains("ticks"), "{message}");
        let (code, _) = read(json!({"request": "dance"})).unwrap_err();
        assert_eq!(code, "invalid-request");
    }
}
