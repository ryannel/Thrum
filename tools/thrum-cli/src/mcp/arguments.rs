//! Check a call's arguments against the schema that `tools/list` gives for the tool, before
//! anything runs, so a wrong name or value is answered at once and by name.

use serde_json::Value;

use crate::{
    command_table::McpEntry,
    refusal::{Refusal, nearest},
};

/// Refuse arguments the tool's schema does not accept, or that leave out what the chosen
/// operation needs.
pub(crate) fn check(tool: &str, entry: &McpEntry, given: &Value) -> Result<(), Refusal> {
    value(tool, &entry.input_schema, given, "")?;
    for need in entry.needs {
        let (chosen, inside) = match need.field.rsplit_once('.') {
            Some((parent, _)) => (at(given, need.field), at(given, parent)),
            None => (at(given, need.field), Some(given)),
        };
        let default = &entry.input_schema["properties"][need.field]["default"];
        if chosen.unwrap_or(default).as_str() != Some(need.value) {
            continue;
        }
        for name in need.needs {
            if inside.and_then(|inside| inside.get(name)).is_none() {
                let field = match need.field.rsplit_once('.') {
                    Some((parent, _)) => format!("{parent}.{name}"),
                    None => (*name).to_owned(),
                };
                return Err(refuse(
                    tool,
                    &field,
                    format!("is needed when `{}` is `{}`", need.field, need.value),
                ));
            }
        }
    }
    Ok(())
}

/// Read the arguments as they are meant. A null stands for an argument left out, as some clients send
/// it, unless the value may be anything. One thing where a list is asked for is a list of one.
pub(crate) fn settle(schema: &Value, given: &mut Value) {
    if schema["type"] == "array" && !given.is_array() {
        *given = Value::Array(vec![given.take()]);
    }
    match given {
        Value::Object(fields) => {
            let shapes = &schema["properties"];
            fields.retain(|name, value| !value.is_null() || shapes[name]["type"].is_null());
            for (name, value) in fields {
                settle(&shapes[name.as_str()], value);
            }
        }
        Value::Array(items) => {
            for item in items {
                settle(&schema["items"], item);
            }
        }
        _ => {}
    }
}

fn at<'a>(given: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.')
        .try_fold(given, |value, name| value.get(name))
}

fn refuse(tool: &str, field: &str, problem: impl std::fmt::Display) -> Refusal {
    let subject = if field.is_empty() {
        "the arguments".to_owned()
    } else {
        format!("`{field}`")
    };
    Refusal::new("invalid-arguments", format!("{tool}: {subject} {problem}"))
        .with("tool", tool)
        .with("field", field)
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}.{name}")
    }
}

fn value(tool: &str, schema: &Value, given: &Value, path: &str) -> Result<(), Refusal> {
    let kinds: Vec<&str> = match &schema["type"] {
        Value::String(kind) => vec![kind],
        Value::Array(kinds) => kinds.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    if !kinds.is_empty() && !kinds.iter().any(|kind| is(kind, given)) {
        let wanted = kinds.join(" or ");
        return Err(refuse(
            tool,
            path,
            format!(
                "must be {} {wanted}, not {}",
                article(&wanted),
                shown(given)
            ),
        )
        .with("expected", wanted));
    }
    if let Some(allowed) = schema["enum"].as_array()
        && !allowed.contains(given)
    {
        let names: Vec<_> = allowed.iter().filter_map(Value::as_str).collect();
        return Err(refuse(
            tool,
            path,
            format!("must be one of {}, not {}", names.join(", "), shown(given)),
        )
        .with("allowed", allowed.clone()));
    }
    if let Some(number) = given.as_f64() {
        range(tool, schema, number, path)?;
    }
    if let Some(items) = given.as_array() {
        list(tool, schema, items, path)?;
    }
    if let Some(fields) = given.as_object() {
        object(tool, schema, fields, path)?;
    }
    Ok(())
}

fn range(tool: &str, schema: &Value, number: f64, path: &str) -> Result<(), Refusal> {
    let (least, most) = (schema["minimum"].as_f64(), schema["maximum"].as_f64());
    if least.is_none_or(|least| number >= least) && most.is_none_or(|most| number <= most) {
        return Ok(());
    }
    let allowed = match (least, most) {
        (Some(least), Some(most)) => format!("from {least} to {most}"),
        (Some(least), None) => format!("{least} or more"),
        (_, most) => format!("{} or less", most.unwrap_or_default()),
    };
    Err(refuse(tool, path, format!("must be {allowed}, not {number}")).with("allowed", allowed))
}

fn list(tool: &str, schema: &Value, items: &[Value], path: &str) -> Result<(), Refusal> {
    let count = items.len() as u64;
    let least = schema["minItems"].as_u64().unwrap_or(0);
    let most = schema["maxItems"].as_u64().unwrap_or(u64::MAX);
    if count < least || count > most {
        let allowed = if most == u64::MAX {
            format!("{least} or more")
        } else if least == most {
            least.to_string()
        } else {
            format!("{least} to {most}")
        };
        return Err(refuse(
            tool,
            path,
            format!("must hold {allowed} items, not {count}"),
        )
        .with("allowed", allowed));
    }
    if schema["uniqueItems"] == true
        && let Some(again) = (1..items.len()).find(|&index| items[..index].contains(&items[index]))
    {
        let problem = format!("holds {} twice", items[again]);
        return Err(refuse(tool, path, problem));
    }
    if let Some(shape) = schema.get("items") {
        for (index, item) in items.iter().enumerate() {
            value(tool, shape, item, &format!("{path}[{index}]"))?;
        }
    }
    Ok(())
}

fn object(
    tool: &str,
    schema: &Value,
    fields: &serde_json::Map<String, Value>,
    path: &str,
) -> Result<(), Refusal> {
    let known = schema["properties"].as_object();
    let names = || {
        known
            .into_iter()
            .flat_map(|known| known.keys().map(String::as_str))
    };
    if schema["additionalProperties"] == false
        && let Some(unknown) = fields
            .keys()
            .find(|name| names().all(|known| known != *name))
    {
        let field = join(path, unknown);
        let allowed: Vec<_> = names().collect();
        let problem = match nearest(unknown, names(), 1).first() {
            Some(near) => format!("is not an argument. Did you mean `{near}`?"),
            None if allowed.is_empty() => "is not an argument. This takes none".to_owned(),
            None => format!("is not an argument. It takes {}", allowed.join(", ")),
        };
        return Err(refuse(tool, &field, problem).with("allowed", allowed));
    }
    for name in schema["required"].as_array().into_iter().flatten() {
        let name = name.as_str().unwrap_or_default();
        if !fields.contains_key(name) {
            let field = join(path, name);
            let shape = &schema["properties"][name];
            let about = shape["description"].as_str().unwrap_or_default();
            let mut refusal = refuse(tool, &field, format!("is missing. {about}").trim_end());
            if let Some(allowed) = shape.get("enum") {
                refusal = refusal.with("allowed", allowed.clone());
            }
            return Err(refusal);
        }
    }
    for (name, given) in fields {
        if let Some(shape) = known.and_then(|known| known.get(name)) {
            value(tool, shape, given, &join(path, name))?;
        }
    }
    Ok(())
}

fn is(kind: &str, given: &Value) -> bool {
    match kind {
        "string" => given.is_string(),
        "boolean" => given.is_boolean(),
        "integer" => given.is_i64() || given.is_u64(),
        "number" => given.is_number(),
        "array" => given.is_array(),
        "object" => given.is_object(),
        "null" => given.is_null(),
        _ => true,
    }
}

fn article(kind: &str) -> &'static str {
    if kind.starts_with(['a', 'i', 'o']) {
        "an"
    } else {
        "a"
    }
}

fn shown(given: &Value) -> String {
    let mut text = given.to_string();
    if text.chars().count() > 60 {
        text = text.chars().take(57).chain("...".chars()).collect();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn refused(tool: &str, given: &Value) -> Value {
        let table = crate::command_table::CommandTable::default_table().unwrap();
        let refusal = check(tool, table.find_mcp(tool).unwrap(), given).unwrap_err();
        crate::refusal::document(&refusal)
    }

    #[test]
    fn a_null_is_left_out_and_one_thing_is_a_list_of_one_at_any_depth() {
        let table = crate::command_table::CommandTable::default_table().unwrap();
        for (tool, mut given, kept) in [
            (
                "input",
                json!({"seat": 0, "ticks": null, "edit": {"kind": "press", "x": null}}),
                json!({"seat": 0, "edit": {"kind": "press"}}),
            ),
            (
                "takes",
                json!({"read": [{"resource": "Run", "entity": null}], "pin": null}),
                json!({"read": [{"resource": "Run"}]}),
            ),
            (
                "takes",
                json!({"read": {"entity": "7", "components": "Health"}}),
                json!({"read": [{"entity": "7", "components": ["Health"]}]}),
            ),
            (
                "edit",
                json!({"value": null, "nmae": null}),
                json!({"value": null, "nmae": null}),
            ),
        ] {
            settle(&table.find_mcp(tool).unwrap().input_schema, &mut given);
            assert_eq!(given, kept);
        }
    }

    #[test]
    fn a_wrong_argument_is_refused_by_name_with_what_is_allowed() {
        for (tool, given, field, said) in [
            ("entities", json!({"limit": 4}), "group", "is missing"),
            (
                "entities",
                json!({"group": {}, "limit": 4}),
                "group.by",
                "is missing",
            ),
            (
                "entities",
                json!({"group": {"by": "prefab"}, "limit": 4}),
                "group.name",
                "is needed when `group.by` is `prefab`",
            ),
            (
                "entities",
                json!({"group": {"by": "tag", "name": "x"}, "limit": 4}),
                "group.by",
                "must be one of prefab, component, unassigned, not \"tag\"",
            ),
            (
                "entities",
                json!({"group": {"by": "unassigned"}, "limit": "4"}),
                "limit",
                "must be an integer, not \"4\"",
            ),
            (
                "entities",
                json!({"group": {"by": "unassigned"}, "limit": 1, "component": []}),
                "component",
                "Did you mean `components`?",
            ),
            ("stop", json!({"now": true}), "now", "This takes none"),
            (
                "time",
                json!({"operation": "step"}),
                "ticks",
                "is needed when",
            ),
            (
                "time",
                json!({"operation": "step", "ticks": 121}),
                "ticks",
                "must be from 1 to 120, not 121",
            ),
            (
                "input",
                json!({"seat": 0, "map": "M", "field": "f", "edit": {"kind": "tap"}}),
                "edit.kind",
                "must be one of press, hold, release, steer",
            ),
            (
                "input",
                json!({"seat": 0, "map": "M", "field": "f", "edit": {"kind": "steer"}}),
                "edit.x",
                "is needed when `edit.kind` is `steer`",
            ),
            (
                "takes",
                json!({"read": [{"resorce": "Run"}]}),
                "read[0].resorce",
                "Did you mean `resource`?",
            ),
            (
                "experiment",
                json!({"frames": [0, 0]}),
                "frames",
                "holds 0 twice",
            ),
            (
                "experiment",
                json!({"frames": [0, 400]}),
                "frames[1]",
                "must be from 0 to 120",
            ),
            (
                "takes",
                json!({"operation": "opne"}),
                "operation",
                "must be one of list",
            ),
            ("settings", json!([]), "", "the arguments must be an object"),
        ] {
            let told = refused(tool, &given);
            assert_eq!(told["field"], field, "{told}");
            assert_eq!(told["error_code"], "invalid-arguments");
            assert!(told["error"].as_str().unwrap().contains(said), "{told}");
        }
        let kinds = refused("entities", &json!({"group": {"by": 3}, "limit": 1}));
        assert_eq!(kinds["expected"], "string");
        let choices = refused("start", &json!({"target": "web"}));
        assert_eq!(
            choices["allowed"],
            json!(["offscreen", "mac-metal", "chrome-webgpu", "attach"])
        );
    }
}
