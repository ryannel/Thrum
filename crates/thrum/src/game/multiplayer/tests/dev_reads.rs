use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    time::Duration,
};

use serde_json::{Value, json};
use thrum_network::session::{Controls, Settings, World};
use thrum_transport::{
    Profile,
    memory::{Conditioner, Memory},
};

use super::{
    super::world::Role,
    baseline::{Feel, Hero, world},
};
use crate::TestGame;

fn attach(game: &mut TestGame) -> BufReader<TcpStream> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    game.__dev_connect(listener.local_addr().unwrap()).unwrap();
    let (stream, _) = listener.accept().unwrap();
    stream.set_nodelay(true).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    BufReader::new(stream)
}

fn send_queries(stream: &mut BufReader<TcpStream>) {
    let requests = [
        json!({"request":"resource", "name":"Feel", "field":["speed"]}),
        json!({"request":"entities", "group":{"by":"component", "name":"Hero"}, "components":["Hero"], "limit":2}),
        json!({"request":"set_setting", "key":"feel.speed", "value":7}),
        json!({"request":"input", "seat":0, "map":"Flight", "field":"fire", "edit":{"kind":"press"}}),
        json!({"request":"pause"}),
        json!({"request":"step", "ticks":1}),
        json!({"request":"set_resource", "name":"Age", "field":["0"], "value":99}),
    ];
    let mut messages = String::new();
    for (id, mut request) in requests.into_iter().enumerate() {
        request["id"] = Value::from(id);
        messages.push_str(&request.to_string());
        messages.push('\n');
    }
    stream.get_mut().write_all(messages.as_bytes()).unwrap();
}

fn responses(stream: &mut BufReader<TcpStream>, host: bool) {
    for id in 0..7 {
        let mut reply = String::new();
        assert_ne!(stream.read_line(&mut reply).unwrap(), 0);
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(reply["id"], id);
        if id == 0 {
            assert!(reply["tick"].as_u64().unwrap() >= 16, "{reply}");
            assert_eq!(reply["result"].as_f64(), Some(1.0));
        } else if id == 1 {
            assert!(reply["tick"].as_u64().unwrap() >= 16, "{reply}");
            let entities = reply["result"].as_array().unwrap();
            assert_eq!(entities.len(), 2);
            for row in entities {
                assert_eq!(row["components"]["Hero"]["health"], 80);
            }
        } else if !host {
            assert!(
                reply["error"].as_str().is_some_and(|e| !e.is_empty()),
                "expected guest refusal for id {id}: {reply}"
            );
        }
    }
}

#[test]
fn live_match_worlds_expose_committed_dev_reads_without_accepting_writes() {
    let settings = Settings::default();
    let period = u64::from(settings.tick_us);
    let mut home = world(Role::Listen);
    let mut guest = world(Role::Replica {
        windowed_host: true,
    });
    let mut home_tools = attach(&mut home.game);
    let mut guest_tools = attach(&mut guest.game);
    let mut host = home.host(settings, [2; 16], 0).unwrap();
    let mut memory = Memory::new(Profile::default(), Conditioner::default()).unwrap();
    let [peer, authority] = memory.connect().unwrap();
    host.connect(authority, 0).unwrap();
    let mut client = super::client(guest, peer, 0);

    host.start(0);
    let mut digests = std::collections::BTreeMap::new();
    for tick in 1..=90 {
        let now = tick * period;
        memory.advance(now / 1_000);
        host.advance(now, tick);
        digests.insert(host.world().tick(), host.world().digest());
        memory.advance(now / 1_000);
        client.advance(now, |_| Controls::axes([0.0; 3])).unwrap();
        while client.result().is_some() {}
        if tick == 70 {
            send_queries(&mut guest_tools);
            let mut host_reads = String::new();
            for (id, mut request) in [
                json!({"request":"resource", "name":"Feel", "field":["speed"]}),
                json!({"request":"entities", "group":{"by":"component", "name":"Hero"}, "components":["Hero"], "limit":2}),
            ]
            .into_iter()
            .enumerate()
            {
                request["id"] = Value::from(id);
                host_reads.push_str(&request.to_string());
                host_reads.push('\n');
            }
            home_tools
                .get_mut()
                .write_all(host_reads.as_bytes())
                .unwrap();
        }
    }

    assert!(client.world().epoch().0 >= 1);
    assert!(host.take_divergence().is_none());
    for id in 0..2 {
        let mut reply = String::new();
        assert_ne!(home_tools.read_line(&mut reply).unwrap(), 0);
        let reply: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(reply["id"], id);
        assert!(reply["error"].is_null(), "{reply}");
    }
    responses(&mut guest_tools, false);
    client.settle();
    for game in [&host.world().game, &client.world().game] {
        assert_eq!(game.resource::<Feel>().unwrap().speed, 1);
        assert!(game.players().iter().all(|player| {
            game.get::<Hero>(game.character(player).unwrap())
                .unwrap()
                .health
                == 80
        }));
    }
    assert_eq!(
        digests.get(&client.world().tick()),
        Some(&client.world().digest())
    );
    println!(
        "host and guest confirmed digest {:016x} at tick {} with Feel.speed=1 and Hero.health=80 on both seats",
        client.world().digest(),
        client.world().tick(),
    );
}
