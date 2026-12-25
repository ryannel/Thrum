//! Validate the complete schedule before an edit or step. A request may
//! contain seat actions and a read. Never forward arbitrary broker commands.
use super::{Result, Value, json};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Plan {
    pub(super) frames: Vec<u64>,
    pub(super) actions: Vec<Value>,
    pub(super) read: Option<Value>,
}

fn fields(value: &Value, permitted: &[&str]) -> Result<()> {
    for name in value.as_object().ok_or("expected an object")?.keys() {
        if !permitted.contains(&name.as_str()) {
            return Err(format!("unknown experiment field {name}").into());
        }
    }
    Ok(())
}

fn frames(value: &Value) -> Result<Vec<u64>> {
    let offsets = value.as_array().ok_or("frames must be a list")?;
    if !(1..=12).contains(&offsets.len()) {
        return Err("choose 1 to 12 submitted frames".into());
    }
    let mut result = Vec::new();
    for frame in offsets {
        let tick = frame
            .as_u64()
            .filter(|n| *n <= 120)
            .ok_or("each frame must be a tick offset from 0 to 120")?;
        if result.last().is_some_and(|last| *last > tick) {
            return Err("list frame offsets in order, earliest first".into());
        }
        result.push(tick);
    }
    Ok(result)
}

pub(super) fn actions(value: &Value, end: u64) -> Result<Vec<Value>> {
    let list = value.as_array().ok_or("actions must be a list")?;
    if list.len() > 32 {
        return Err("use at most 32 seat actions".into());
    }
    let mut steps = Vec::with_capacity(list.len());
    for input in list {
        fields(input, &["at", "seat", "map", "field", "edit", "ticks"])?;
        let mut action = input.clone();
        let at = action
            .get("at")
            .map_or(Some(0), Value::as_u64)
            .filter(|offset| *offset < end)
            .ok_or("an action starts before the last frame")?;
        let seat = action
            .get("seat")
            .map_or(Some(0), Value::as_u64)
            .filter(|n| *n <= 255)
            .ok_or("invalid seat number")?;
        action["at"] = at.into();
        action["seat"] = seat.into();
        if !action["map"].is_string() || !action["field"].is_string() {
            return Err("an action needs its map and field".into());
        }
        let edit = &action["edit"];
        match edit["kind"].as_str() {
            Some("steer") => {
                fields(edit, &["kind", "x", "y"])?;
                let valid = |v: &Value| v.as_f64().is_some_and(|v| v.abs() <= f64::from(f32::MAX));
                if !valid(&edit["x"]) || !edit.get("y").is_none_or(valid) {
                    return Err("steer needs a finite x and optional y".into());
                }
            }
            Some("press" | "release" | "hold") => fields(edit, &["kind"])?,
            _ => return Err("choose press, hold, release or steer for edit.kind".into()),
        }
        if edit["kind"] == "release" {
            if action.get("ticks").is_some() {
                return Err("release takes no duration".into());
            }
        } else {
            let ticks = action
                .get("ticks")
                .map_or(Some(1), Value::as_u64)
                .filter(|n| (1..=120).contains(n))
                .ok_or("specify an action duration of 1 to 120 ticks")?;
            if edit["kind"] == "press" && ticks != 1 {
                return Err("a press lasts one tick".into());
            }
            action["ticks"] = ticks.into();
        }
        steps.push(action);
    }
    steps.sort_by_key(|step| step["at"].as_u64());
    Ok(steps)
}

pub(super) fn read(value: &Value) -> Result<Value> {
    fields(value, &["resource", "entity", "components", "field"])?;
    for key in ["field", "components"] {
        if let Some(list) = value.get(key)
            && !list
                .as_array()
                .is_some_and(|items| items.iter().all(Value::is_string))
        {
            return Err(format!("{key} must be a list of names").into());
        }
    }
    let field = value.get("field").cloned().unwrap_or_else(|| json!([]));
    match (value.get("resource"), value.get("entity")) {
        (Some(name), None) if name.is_string() && value.get("components").is_none() => {
            Ok(json!({"request":"resource","name":name,"field":field}))
        }
        (None, Some(id)) if id.is_string() => {
            let components = value
                .get("components")
                .cloned()
                .unwrap_or_else(|| json!([]));
            Ok(json!({"request":"entity","entity":id,"components":components,"field":field}))
        }
        _ => Err("choose a resource name or a stable entity ID to read".into()),
    }
}

impl Plan {
    pub(super) fn parse(input: &Value, previous: Option<&Self>) -> Result<Self> {
        fields(
            input,
            &[
                "frames", "actions", "read", "label", "pairs", "pin", "small",
            ],
        )?;
        if input
            .get("label")
            .is_some_and(|v| v.as_str().is_none_or(|s| s.len() > 128))
            || ["pairs", "pin", "small"]
                .iter()
                .any(|key| input.get(key).is_some_and(|v| !v.is_boolean()))
        {
            return Err("use a short label and boolean pairs, pin or small".into());
        }
        let repeat = previous.filter(|_| input.get("frames").is_none());
        let frames = if let Some(list) = input.get("frames") {
            frames(list)?
        } else {
            repeat.map_or_else(|| vec![0], |plan| plan.frames.clone())
        };
        let end = *frames.last().expect("nonempty list");
        let actions = if let Some(list) = input.get("actions") {
            actions(list, end)?
        } else {
            repeat.map_or_else(Vec::new, |plan| plan.actions.clone())
        };
        let read = if let Some(query) = input.get("read") {
            Some(read(query)?)
        } else {
            repeat.and_then(|plan| plan.read.clone())
        };
        let plan = Self {
            frames,
            actions,
            read,
        };
        if json!([plan.actions, plan.read]).to_string().len() > 24 * 1024 {
            return Err("actions and read together exceed 24 KiB".into());
        }
        let mut at = 0;
        for &end in &plan.frames {
            if plan.requests(at, end).len() > crate::tools_page::MAX_REQUESTS {
                return Err("too many actions between frames. Add an intermediate sample".into());
            }
            at = end;
        }
        Ok(plan)
    }

    /// Fill a single broker turn up to the next requested picture.
    /// Action changes between picture offsets still run on their own tick.
    pub(super) fn requests(&self, mut at: u64, end: u64) -> Vec<Value> {
        let mut requests = Vec::new();
        for action in &self.actions {
            let offset = action["at"].as_u64().expect("validated offset");
            if !(at..end).contains(&offset) {
                continue;
            }
            if offset > at {
                requests.push(json!({"request":"step","ticks":offset-at}));
                at = offset;
            }
            let mut action = action.clone();
            action
                .as_object_mut()
                .expect("validated action")
                .remove("at");
            action["request"] = "input".into();
            requests.push(action);
        }
        if end > at {
            requests.push(json!({"request":"step","ticks":end-at}));
        }
        requests.extend(self.read.clone());
        requests.push(json!({"request":"picture"}));
        requests
    }
}
