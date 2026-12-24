use super::*;
use crate::mcp::beside::watched;

fn watch(asks: &[Value]) -> Watch {
    let asks = asks.iter().map(|ask| watched(ask).expect("a request"));
    Watch::new(asks.collect())
}

/// The answer of a game to a watched component: each thing's ID and what the component holds.
fn rows(name: &str, things: &[(u32, Value)]) -> Vec<Option<Value>> {
    let row = |(id, held): &(u32, Value)| {
        // Each side lists what else a thing has, which is not watched.
        json!({"entity": format!("{id:032x}"), "components": {name: held}, "has": [name, id]})
    };
    let rows: Value = things.iter().map(row).collect();
    vec![Some(json!({"tick": 1, "result": rows}))]
}

fn catalog(section: &str, name: &str, fields: &Value) -> Value {
    json!({section: [{"name": format!("leap::rules::{name}"), "fields": fields}]})
}

fn told(watch: &Watch) -> Value {
    let mut answer = json!({});
    watch.tell(&mut answer);
    answer
}

fn id(number: u32) -> String {
    format!("{number:032x}")
}

#[test]
fn an_edit_that_adds_a_field_does_not_hide_the_tick_at_which_two_versions_part() {
    let mut hero = watch(&[json!({"component": "Hero"})]);
    let velocity = json!({"x": "f32", "y": "f32"});
    let now = catalog(
        "components",
        "Hero",
        &json!({"velocity": velocity, "played": "u32", "air": "f32"}),
    );
    let before = catalog(
        "components",
        "Hero",
        &json!({"velocity": velocity, "air": "u32"}),
    );
    hero.learn(Some([&now, &before]));
    // The edited version entered its scene again, so its hero has another ID.
    let mut step = |offset: u64, up: [f64; 2]| {
        let held = |up: f64| json!({"x": 1.0, "y": up});
        let a = rows(
            "Hero",
            &[(
                6,
                json!({"velocity": held(up[0]), "played": offset, "air": 0.0}),
            )],
        );
        let b = rows("Hero", &[(3, json!({"velocity": held(up[1]), "air": 0}))]);
        hero.compare([offset + 1, offset], [&a, &b]);
        told(&hero)
    };
    for offset in 0..21 {
        let answer = step(offset, [0.0, 0.0]);
        assert_eq!(answer["first_difference"], Value::Null, "{answer}");
        assert_eq!(
            answer["only_on_one_side"],
            json!([{"watch": {"component": "Hero"}, "at": "Hero.played", "side": "a"}])
        );
        assert!(answer.get("not_compared").is_none(), "{answer}");
    }
    assert_eq!(
        step(21, [18.0, 16.0])["first_difference"],
        json!({"tick": 22, "offset": 21, "watch": {"component": "Hero"}, "fields": [
            {"at": "Hero.velocity.y", "a": 18.0, "b": 16.0, "entity": {"a": id(6), "b": id(3)}},
        ]})
    );
    // It keeps the first.
    assert_eq!(step(22, [9.0, 1.0])["first_difference"]["offset"], 21);
}

#[test]
fn a_thing_stays_a_pair_while_others_come_and_go() {
    let coins = |things: &[(u32, i32)]| {
        let things: Vec<_> = things
            .iter()
            .map(|(id, x)| (*id, json!({"x": x})))
            .collect();
        rows("Coin", &things)
    };
    let mut watch = watch(&[json!({"component": "Coin"})]);
    let shape = catalog("components", "Coin", &json!({"x": "i32"}));
    watch.learn(Some([&shape, &shape]));
    let compare = |watch: &mut Watch, offset, a: &[(u32, i32)], b: &[(u32, i32)]| {
        watch.compare([offset, offset], [&coins(a), &coins(b)]);
        told(watch)["first_difference"].clone()
    };
    // Each side numbers its things its own way, and both take the middle one.
    let both = compare(
        &mut watch,
        0,
        &[(4, 1), (5, 2), (6, 3)],
        &[(1, 1), (2, 2), (3, 3)],
    );
    assert_eq!(both, Value::Null);
    assert_eq!(
        compare(&mut watch, 1, &[(4, 1), (6, 3)], &[(1, 1), (3, 3)]),
        Value::Null
    );
    watch.mark();

    // Now one side alone takes one, and only that one is told of.
    let parted = compare(&mut watch, 2, &[(6, 3)], &[(1, 1), (3, 3)]);
    assert_eq!(
        parted["fields"],
        json!([{"at": "", "a": null, "b": {"Coin": {"x": 1}}, "entity": {"a": null, "b": id(1)}}])
    );
    // Back at the mark they have not parted, and the first two are a pair again.
    watch.rewind(1);
    assert_eq!(told(&watch)["first_difference"], Value::Null);
    let moved = compare(&mut watch, 2, &[(4, 9), (6, 3)], &[(1, 1), (3, 3)]);
    assert_eq!(
        moved["fields"][0]["entity"],
        json!({"a": id(4), "b": id(1)})
    );
}

#[test]
fn one_more_thing_on_a_side_is_all_that_differs() {
    let mut watch = watch(&[json!({"component": "Post"})]);
    let post = |x: i32| json!({"x": x});
    let a = rows(
        "Post",
        &[(1, post(50)), (2, post(1)), (3, post(2)), (4, post(3))],
    );
    let b = rows("Post", &[(1, post(1)), (2, post(2)), (3, post(3))]);
    let shape = catalog("components", "Post", &json!({"x": "i32"}));
    watch.learn(Some([&shape, &shape]));
    watch.compare([1, 0], [&a, &b]);
    let fields = told(&watch)["first_difference"]["fields"].clone();
    assert_eq!(
        fields,
        json!([{"at": "", "a": {"Post": {"x": 50}}, "b": null, "entity": {"a": id(1), "b": null}}])
    );
}

#[test]
fn every_thing_is_compared_or_said_not_to_be() {
    let dots = |count: u32, last: f64| {
        let held = |nth| if nth == count - 1 { last } else { 0.0 };
        let things: Vec<_> = (0..count)
            .map(|nth| (nth, json!({"0": held(nth)})))
            .collect();
        rows("Dot", &things)
    };
    let shape = catalog("components", "Dot", &json!({"0": "f32"}));
    let compare = |count| {
        let mut watch = watch(&[json!({"component": "Dot"})]);
        watch.learn(Some([&shape, &shape]));
        watch.compare([10, 10], [&dots(count, 160.0), &dots(count, 200.0)]);
        told(&watch)
    };
    let answer = compare(70);
    assert_eq!(
        answer["first_difference"]["fields"],
        json!([{"at": "Dot.0", "a": 160.0, "b": 200.0, "entity": id(69)}])
    );
    let most = u32::try_from(MOST_WATCHED).expect("a small number");
    let answer = compare(most + 1);
    assert_eq!(answer["first_difference"], Value::Null);
    assert_eq!(
        answer["not_compared"][0]["watch"],
        json!({"component": "Dot"})
    );
    let why = answer["not_compared"][0]["why"].as_str().expect("why");
    assert!(why.starts_with("more than 10000 things have it"), "{why}");
}

#[test]
fn values_that_part_are_named_by_their_place() {
    let mut run = watch(&[json!({"resource": "Run"})]);
    let shape = json!({"height": "f32", "place": {"x": "i32", "y": "i32"}, "path": "[i32; 2]", "of": {"<seat>": {"value": "u32"}}});
    let shape = catalog("resources", "Run", &shape);
    run.learn(Some([&shape, &shape]));
    let reply = |value: Value| [Some(json!({"result": value}))];
    let a =
        json!({"height": 3, "place": {"x": 1, "y": 2}, "path": [1, 2], "of": {"0": {"value": 1}}});
    // A seat that only one side has is no field of a version. 3.0 is 3, which an edit made a fraction.
    let b = json!({"height": 3.0, "place": {"x": 1, "y": 5}, "path": [1, 3], "of": {"0": {"value": 1}, "1": {"value": 0}}});
    run.compare([1, 0], [&reply(a), &reply(b)]);
    assert_eq!(
        told(&run)["first_difference"]["fields"],
        json!([
            {"at": "of.1", "a": null, "b": {"value": 0}},
            {"at": "path.1", "a": 2, "b": 3},
            {"at": "place.y", "a": 2, "b": 5},
        ])
    );
}

#[test]
fn a_field_of_one_version_is_found_wherever_a_shape_can_hold_it() {
    let shape = |more: bool| {
        let mut item = json!({"count": "u32"});
        let mut walking = json!({"$variant": "Walking", "speed": "f32"});
        if more {
            item["name"] = "Text<8>".into();
            walking["since"] = "u64".into();
        }
        json!({
            "bag": {"list": item, "most": 4},
            "seats": {"<seat>": {"value": item}, "departed": [{"value": item}]},
            "held": {"optional": item},
            "pair": [item, "u32"],
            "state": {"one_of": [{"$variant": "Still"}, walking]},
            "mood": {"$variant": ["Calm", "Angry"]},
        })
    };
    let mut found = Vec::new();
    lone_fields(0, &shape(false), &shape(true), &mut Vec::new(), &mut found);
    let places: Vec<_> = found
        .iter()
        .map(|field| (field.side, field.at.join(".")))
        .collect();
    let expected = [
        "bag.*.name",
        "held.name",
        "pair.0.name",
        "seats.*.value.name",
        "seats.departed.*.value.name",
        "state.since",
    ];
    assert_eq!(places, expected.map(|at| (1, at.to_owned())));
}

#[test]
fn a_take_without_its_rules_is_compared_where_it_read_and_says_so() {
    let mut run = watch(&[json!({"resource": "Run"})]);
    run.learn(None);
    run.read_only_at(0, &[19, 20, 60]);
    let reply = |value: Value| [Some(json!({"result": value}))];
    let now = |coins| reply(json!({"coins": coins, "played": 7}));
    run.compare([20, 19], [&now(1), &reply(json!({"coins": 1}))]);
    run.compare([21, 20], [&now(1), &reply(json!({"coins": 1}))]);
    // Up to here it was compared at every tick.
    assert!(told(&run).get("not_compared").is_none());
    run.compare([22, 21], [&now(3), &[None]]);
    let answer = told(&run);
    assert_eq!(answer["first_difference"], Value::Null);
    let why = &answer["not_compared"][0]["why"];
    assert_eq!(
        why,
        "the take read it at +19 to +20, +60 ticks, and it is compared there alone"
    );
    // Nothing says whether the rules of that take had the field.
    assert_eq!(answer["only_on_one_side"][0]["at"], "played");
    run.compare([61, 60], [&now(2), &reply(json!({"coins": 1}))]);
    assert_eq!(told(&run)["first_difference"]["offset"], 60);
}
