use super::*;
use crate::mcp::tool_result;

#[test]
fn interleave_controls_and_steps_without_shifting_the_read_or_picture() -> Result<()> {
    let turn = json!({"map":"Pilot","field":"wheel","edit":{"kind":"steer","x":-1}});
    let press = json!({"map":"Pilot","field":"trim","at":2,"edit":{"kind":"press"}});
    let plan = Plan::parse(
        &json!({"frames":[0,3,7],"actions":[press,turn],
        "read":{"resource":"Helm","field":["drift"]}}),
        None,
    )?;
    let read = json!({"request":"resource","name":"Helm","field":["drift"]});
    let picture = json!({"request":"picture"});
    assert_eq!(plan.requests(0, 0), vec![read.clone(), picture.clone()]);
    assert_eq!(
        plan.requests(0, 3),
        vec![
            json!({"request":"input","map":"Pilot","field":"wheel","seat":0,
            "ticks":1,"edit":{"kind":"steer","x":-1}}),
            json!({"request":"step","ticks":2}),
            json!({"request":"input","map":"Pilot","field":"trim","seat":0,
            "ticks":1,"edit":{"kind":"press"}}),
            json!({"request":"step","ticks":1}),
            read.clone(),
            picture.clone()
        ]
    );
    assert_eq!(
        plan.requests(3, 7),
        vec![json!({"request":"step","ticks":4}), read, picture]
    );
    assert_eq!(Plan::parse(&json!({}), Some(&plan))?, plan);
    let reset = Plan::parse(&json!({"frames":[0]}), Some(&plan))?;
    assert_eq!(reset, Plan::parse(&json!({}), None)?);
    assert!(reset.actions.is_empty() && reset.read.is_none());
    Ok(())
}

#[test]
fn a_repeated_offset_pictures_the_paused_tick_again_without_a_step() -> Result<()> {
    let plan = Plan::parse(&json!({"frames":[12,12]}), None)?;
    let picture = json!({"request":"picture"});
    assert_eq!(
        plan.requests(0, 12),
        vec![json!({"request":"step","ticks":12}), picture.clone()]
    );
    assert_eq!(plan.requests(12, 12), vec![picture]);
    Ok(())
}

#[test]
fn refuse_bad_schedules_before_any_step_or_reload() {
    let action = json!({"map":"Pilot","field":"wheel","edit":{"kind":"steer","x":1}});
    for bad in [
        json!({"frames":[]}),
        json!({"frames":[2,1]}),
        json!({"frames":[0.5]}),
        json!({"frames":[121]}),
        json!({"actions":[action]}),
        json!({"frames":[1],"actions":vec![action.clone();32]}),
        json!({"frames":[1],"actions":[{"map":"Pilot","field":"wheel","edit":{"kind":"steer"}}]}),
        json!({"frames":[1],"actions":[{"request":"resume"}]}),
        json!({"read":{"resource":"Helm","entity":"1"}}),
        json!({"read":{"entity":"1","field":"x"}}),
        json!({"pairs":1}),
        json!({"label":"x".repeat(129)}),
        json!({"library":"other"}),
    ] {
        assert!(Plan::parse(&bad, None).is_err(), "{bad}");
    }
}

#[test]
fn a_turn_keeps_its_events_when_the_session_buffer_is_already_full() -> Result<()> {
    let table = crate::command_table::CommandTable::default_table()?;
    let environment = crate::ProcessEnvironment::default();
    let mut session = Session::new(&table, std::path::Path::new("."), &environment);
    let event = |n: usize| json!({"event":"profile","tick":n});
    for n in 0..crate::mcp::MAX_EVENTS {
        session.remember(event(n));
    }
    session.turn_events = Some(TurnEvents::default());
    for n in 900..914 {
        session.remember(event(n));
    }
    let kept = session.turn_events.take().expect("turn").finish()?;
    assert_eq!(kept, (900..914).map(event).collect::<Vec<_>>());
    assert_eq!(session.events.len(), crate::mcp::MAX_EVENTS);
    let mut flood = TurnEvents::default();
    for n in 0..=16_384 {
        flood.keep(&event(n));
    }
    assert!(flood.finish().is_err());
    Ok(())
}

fn result(tick: u64, label: &str) -> Result<Comparison> {
    Ok(Comparison {
        label: label.into(),
        plan: Plan::parse(&json!({"frames":[1],"read":{"entity":"7"}}), None)?,
        start: json!({"tick":tick,"digest":"a"}),
        samples: vec![json!({"sha256":label,"state":label,"frame":{"png":label}})],
    })
}

#[test]
fn pairs_and_pin_keep_a_chosen_result_until_replaced_or_the_start_changes() -> Result<()> {
    let mut history = History::default();
    let reply = history.compare(result(2, "stock")?, &json!({"pin":true}));
    assert_eq!(reply["images"], json!(["stock"]));
    assert!(reply["comparison"].is_null());
    let reply = history.compare(result(2, "sharp")?, &json!({"pairs":true}));
    let sent = tool_result("experiment", reply);
    assert!(sent["structuredContent"].get("images").is_none());
    let sample = &sent["structuredContent"]["samples"][0];
    assert_eq!(sample["previous_image"], 0);
    assert_eq!(sample["previous_state"], "stock");
    assert_eq!(sample["image"], 1);
    assert_eq!(sample["png_changed"], true);
    assert_eq!(sent["content"][1]["data"], "stock");
    assert_eq!(sent["content"][2]["data"], "sharp");
    let refused = tool_result(
        "experiment",
        json!({
            "error":"unknown input","running":{"frame":{"png":"held","submission":12}}
        }),
    );
    assert_eq!(refused["isError"], true);
    assert_eq!(refused["content"][1]["data"], "held");
    assert_eq!(
        refused["structuredContent"]["running"]["frame"],
        json!({"submission":12})
    );
    let winner = history.compare(result(2, "brake")?, &json!({"pin":false}));
    assert_eq!(winner["comparison"]["label"], "stock");
    let again = history.compare(result(2, "brake")?, &json!({}));
    assert_eq!(again["comparison"]["label"], "brake");
    assert_eq!(again["samples"][0]["png_changed"], false);
    assert!(history.compare(result(3, "next")?, &json!({}))["comparison"].is_null());
    Ok(())
}
