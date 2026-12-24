use std::{
    io::{BufRead as _, BufReader, Write as _},
    net::TcpStream,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use thrum_test_support::Scratch;

use super::*;
use crate::{
    ProcessEnvironment,
    command_table::CommandTable,
    mcp::tool_result,
    tools_page::{Browser, Server},
};

/// What reached either game, in the order it did.
type Heard = Arc<Mutex<Vec<(&'static str, String)>>>;

fn png(size: [u32; 2], colour: [u8; 3]) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    RgbImage::from_pixel(size[0], size[1], image::Rgb(colour))
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("a picture");
    bytes.into_inner()
}

/// A paused game at the far end of a dev link. Its climber stands still for three ticks after
/// `start` and then rises by `speed` in each.
fn game(folder: &Path, side: &'static str, start: u64, speed: u64, heard: &Heard) -> Server {
    let server = Server::start(folder, false, &Browser::default()).expect("a tools server");
    let address = server
        .link
        .as_ref()
        .expect("a link")
        .address()
        .expect("its address");
    let link = TcpStream::connect(address).expect("the link");
    let heard = Arc::clone(heard);
    std::thread::spawn(move || {
        let mut tick = start;
        let mut link = BufReader::new(link);
        let mut line = String::new();
        while link.read_line(&mut line).is_ok_and(|read| read > 0) {
            let request: Value = serde_json::from_str(&line).expect("a request");
            line.clear();
            let what = request["request"].as_str().expect("its name").to_owned();
            heard.lock().expect("the list").push((side, what.clone()));
            let result = match what.as_str() {
                "step" => {
                    tick += request["ticks"].as_u64().expect("ticks");
                    json!("stepped")
                }
                "resource" => {
                    json!({"Climb": {"height": tick.saturating_sub(start + 3) * speed, "kept": 1}})
                }
                "picture" => {
                    json!({"extent": [4, 2], "png": STANDARD.encode(png([4, 2], [u8::try_from(speed).expect("small"); 3]))})
                }
                "mark" => json!({"mark": format!("{tick}-{side}")}),
                "rewind" => {
                    let mark = request["mark"].as_str().expect("a mark");
                    let (at, of) = mark.split_once('-').expect("a tick");
                    assert_eq!(of, side);
                    tick = at.parse().expect("a tick");
                    json!("rewound")
                }
                _ => json!({}),
            };
            let reply = json!({"id": request["id"], "tick": tick, "result": result});
            if writeln!(link.get_mut(), "{reply}").is_err() {
                break;
            }
        }
    });
    let asked = Instant::now();
    while !server.bridge.ready() {
        assert!(asked.elapsed() < Duration::from_secs(9), "the link");
        std::thread::sleep(Duration::from_millis(1));
    }
    server
}

fn attached(server: &Server, client: &str) -> Option<Connection> {
    let socket = server.address.strip_prefix("http://")?.parse().ok()?;
    Some(Connection::Attached {
        socket,
        client: client.to_owned(),
    })
}

/// Two versions that begin at other ticks, the second of which climbs faster.
#[test]
fn two_versions_step_together_and_say_where_they_part() {
    let scratch = Scratch::new("beside");
    let heard = Heard::default();
    let (left, right) = (scratch.join("a"), scratch.join("b"));
    let games = [
        game(&left, "a", 10, 2, &heard),
        game(&right, "b", 11, 3, &heard),
    ];
    let table = CommandTable::default_table().expect("the table");
    let environment = ProcessEnvironment::default();
    let mut session = Session::new(&table, &left, &environment);
    session.running = attached(&games[0], "a");
    let mut other = Session::new(&table, &right, &environment);
    other.running = attached(&games[1], "b");
    let mut both = Beside {
        other: Other::Game(Box::new(other)),
        names: ["now".to_owned(), "before".to_owned()],
        watch: vec![json!({"request": "resource", "name": "Climb", "field": []})],
        from: [0; 2],
        now: [0; 2],
        difference: None,
        marks: None,
        turn: None,
    };
    both.begin(&mut session).expect("both ticks");
    both.look(&mut session).expect("the first look");
    session.beside = Some(Box::new(both));
    heard.lock().expect("the list").clear();

    let mut call = |name: &str, input: Value| session.call_sides(name, input);
    let step = |ticks: u64| json!({"operation": "step", "ticks": ticks});
    let answer = call("time", step(3)).expect("three ticks");
    assert_eq!(
        answer["beside"]["first_difference"],
        Value::Null,
        "{answer}"
    );
    assert_eq!(answer["beside"]["watch"], json!([{"resource": "Climb"}]));
    // Neither starts a tick before the other has finished the last.
    let steps: Vec<_> = heard
        .lock()
        .expect("the list")
        .drain(..)
        .filter(|(_, what)| what == "step")
        .map(|(side, _)| side)
        .collect();
    assert_eq!(steps, ["a", "b", "a", "b", "a", "b"]);

    let marked = call("time", json!({"operation": "mark"})).expect("a mark");
    assert_eq!(marked["result"]["mark"], "13-a");
    let answer = call("time", step(5)).expect("five more");
    let parted = &answer["beside"]["first_difference"];
    assert_eq!(
        (&parted["tick"], &parted["offset"]),
        (&json!(14), &json!(4))
    );
    assert_eq!(
        parted["fields"],
        json!([{"at": "Climb.height", "a": 2, "b": 3}])
    );
    assert_eq!(answer["beside"]["b"]["tick"], 19);

    let pictured = call("picture", json!({})).expect("a joined picture");
    assert_eq!(pictured["result"]["extent"], json!([4 + DIVIDER + 4, 2]));
    assert_eq!(
        (&pictured["result"]["left"], &pictured["result"]["right"]),
        (&json!("now"), &json!("before"))
    );
    let sent = tool_result("picture", pictured);
    assert_eq!(sent["content"][1]["type"], "image", "{sent}");

    // One side alone, and a call that no two can take.
    let read = call("resource", json!({"side": "b", "name": "Climb"})).expect("a read");
    assert_eq!(read["result"]["Climb"]["height"], 15);
    assert!(call("time", json!({"operation": "resume"})).is_err());
    // Back before they parted, they have not.
    let back = call("time", json!({"operation": "rewind", "mark": "13-a"})).expect("both back");
    assert_eq!(back["beside"]["first_difference"], Value::Null, "{back}");
    assert_eq!(
        (&back["tick"], &back["beside"]["b"]["tick"]),
        (&json!(13), &json!(14))
    );
    // Your hands play both, which draws no tick.
    let held = call(
        "input",
        json!({"map": "Steer", "field": "jump", "edit": {"kind": "press"}, "ticks": 1}),
    )
    .expect("both hold it");
    assert_eq!(held["b"], json!({}), "{held}");
}

#[test]
fn a_watched_thing_is_told_as_its_caller_wrote_it() {
    for ask in [
        json!({"resource": "Climb"}),
        json!({"component": "Hero"}),
        json!({"entity": "12", "components": ["Hero"]}),
    ] {
        let request = watched(&ask).expect("a request");
        assert!(request["request"].is_string(), "{request}");
        assert_eq!(asked(&request), ask);
    }
    assert!(watched(&json!({"component": "Hero", "entity": "1"})).is_err());
}

#[test]
fn values_that_part_are_named_by_their_place() {
    let mut found = Vec::new();
    let left = json!({"height": 3, "place": {"x": 1, "y": 2}, "path": [1, 2]});
    let right = json!({"height": 3, "place": {"x": 1, "y": 5}, "path": [1, 3], "new": true});
    apart(&left, &right, "", &mut found);
    assert_eq!(
        json!(found),
        json!([
            {"at": "path.1", "a": 2, "b": 3},
            {"at": "place.y", "a": 2, "b": 5},
            {"at": "new", "a": null, "b": true},
        ])
    );
    found.clear();
    apart(&json!([1]), &json!([1, 2]), "", &mut found);
    assert_eq!(found, [json!({"at": "", "a": [1], "b": [1, 2]})]);
}

#[test]
fn a_joined_picture_holds_both_with_a_line_between() {
    let (whole, extent) =
        joined(&png([6, 4], [200, 0, 0]), &png([3, 2], [0, 0, 200])).expect("joined");
    let whole = image::load_from_memory(&whole)
        .expect("a picture")
        .into_rgb8();
    assert_eq!(extent, [6 + DIVIDER + 3, 4]);
    assert_eq!(whole.dimensions(), (extent[0], extent[1]));
    let at = |x, y| whole.get_pixel(x, y).0;
    assert_eq!(
        [at(5, 3), at(6, 3), at(10, 1), at(10, 3)],
        [[200, 0, 0], [255; 3], [0, 0, 200], [0; 3]]
    );
}

#[test]
fn a_second_version_must_say_what_it_is() {
    let folder = std::env::temp_dir();
    for (beside, says) in [
        (json!({}), "needs `set`, `source` or `take`"),
        (json!({"source": "HEAD", "take": "x"}), "not both"),
    ] {
        let refused = sides(&folder, None, Some(&beside))
            .err()
            .expect("a refusal");
        assert!(refused.to_string().contains(says), "{refused}");
    }
    let set = json!({"set": {"feel.jump_speed": 16}});
    let (first, second) = sides(&folder, None, Some(&set)).expect("two sides");
    assert_eq!(first.name, "the files as they are now");
    let second = second.expect("a second side").name;
    assert_eq!(second, "the files as they are now with feel.jump_speed 16");
}
