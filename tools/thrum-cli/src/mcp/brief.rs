//! Leave out of an answer what it says every time, because its reader pays for every word.
//!
//! The dev link always sends whole replies, for the programs that read them.
use super::Value;

/// Shorten the answer of the tool `name`.
pub(super) fn answer(name: &str, reply: &mut Value) {
    // It only pairs a reply with its request, but for the two whose rows go on until somebody
    // stops them by it.
    if !matches!(name, "watch_entity" | "profile")
        && let Some(reply) = reply.as_object_mut()
    {
        reply.remove("id");
    }
    match name {
        "status" => status(&mut reply["result"]),
        "start" if reply["status"].is_object() => {
            answer("status", &mut reply["status"]);
        }
        "picture" if reply["result"].is_object() => picture(&mut reply["result"]),
        "screen" if reply["picture"].is_object() => picture(&mut reply["picture"]),
        _ => {}
    }
}

/// Shorten the refusal of the tool `name`. An experiment's holds the picture of what still runs.
pub(super) fn refusal(name: &str, reply: &mut Value) {
    if let Some(reply) = reply.as_object_mut() {
        reply.remove("id");
    }
    if name == "experiment"
        && let Some(frame) = reply.pointer_mut("/running/frame")
    {
        picture(frame);
    }
}

fn drop_all(from: &mut Value, names: &[&str]) {
    if let Some(from) = from.as_object_mut() {
        for name in names {
            from.remove(*name);
        }
    }
}

/// What names a picture for `frame_costs`, its tick and its size. A picture between two ticks also
/// says how far.
fn picture(frame: &mut Value) {
    drop_all(frame, &["device_generation", "world_epoch", "timeline"]);
    if frame["fraction"].as_f64() == Some(1.) {
        drop_all(frame, &["older_tick", "fraction"]);
    }
}

fn status(status: &mut Value) {
    if !status.is_object() {
        return;
    }
    drop_all(status, &["version"]);
    if status["in_match"] == false {
        let of_a_match = [
            "in_match",
            "role",
            "windowed_host",
            "can_edit_shared",
            "can_edit_world",
            "seat",
        ];
        drop_all(status, &of_a_match);
    }
    if status["frame_costs"]["armed"] != true {
        drop_all(status, &["frame_costs"]);
    }
    for work in ["profile_work", "frame_cost_work"] {
        if status[work] == 0 {
            drop_all(status, &[work]);
        }
    }
    let sound = &status["sound"];
    if sound["started"] == 0 && sound["music"].is_null() {
        drop_all(status, &["sound"]);
    }
    for part in status["look"]["parts"].as_array_mut().into_iter().flatten() {
        if part["asked"] == part["chosen"] {
            drop_all(part, &["asked"]);
        }
        if part["why"].is_null() {
            drop_all(part, &["why"]);
        }
    }
    if status["look"].is_object() && status["look"]["rate"]["governed"] != true {
        drop_all(&mut status["look"], &["rate"]);
    }
    if status["assets"]["error"].is_null() {
        drop_all(&mut status["assets"], &["error", "failures"]);
    }
    if let Some(status) = status.as_object_mut() {
        status.retain(|_, value| !value.is_null());
    }
}

#[cfg(test)]
mod tests {
    use super::answer;
    use serde_json::json;

    #[test]
    fn an_answer_leaves_out_what_is_always_so_and_keeps_what_is_not() {
        let mut status = json!({"id":4,"tick":19,"result":{
            "version":1,"paused":true,"in_match":false,"role":"solo","seat":0,
            "frame_costs":{"armed":false},"profile_work":0,"frame_cost_work":7,
            "sound":{"output":"muted","started":0,"unheard":[],"music":null},
            "look":{"parts":[{"part":"bounce","asked":"on","chosen":"on","why":null},
                {"part":"rays","asked":"on","chosen":"off","why":"no hardware"}],
                "rate":{"governed":false}}}});
        answer("status", &mut status);
        assert_eq!(
            status,
            json!({"tick":19,"result":{"paused":true,"frame_cost_work":7,
                "look":{"parts":[{"part":"bounce","chosen":"on"},
                    {"part":"rays","asked":"on","chosen":"off","why":"no hardware"}]}}})
        );
        let frame = |fraction: f64| {
            json!({"result":{"submission":3,"device_generation":1,"world_epoch":"a",
                "timeline":2,"older_tick":8,"newer_tick":9,"fraction":fraction,"extent":[2,1]}})
        };
        let mut still = frame(1.);
        answer("picture", &mut still);
        assert_eq!(
            still["result"],
            json!({"submission":3,"newer_tick":9,"extent":[2,1]})
        );
        let mut refused = json!({"id":3,"error":"no","running":{"frame":frame(1.)["result"]}});
        super::refusal("experiment", &mut refused);
        assert_eq!(
            refused,
            json!({"error":"no","running":{"frame":{"submission":3,"newer_tick":9,"extent":[2,1]}}})
        );
        // Only this says what to stop.
        let mut watched = json!({"id":7,"tick":19,"result":null});
        answer("profile", &mut watched);
        assert_eq!(watched["id"], 7);
        let mut moving = frame(0.5);
        answer("picture", &mut moving);
        assert_eq!(moving["result"]["older_tick"], 8);
    }
}
