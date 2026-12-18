//! WP24: one profile choice per device generation decides what is fetched and what resolves.

use super::{BASE, FakeServer, block_on, manifest};
use crate::{ContentHash, DevClient, ProductKind, Profile, ProfileChoice};

use Profile::{AppleAstc as Astc, DesktopBc as Bc, Portable};

/// Logical names whose cooked variants differ, so each choice has its own winners.
const NAMES: [(&str, ProductKind, &[Profile]); 6] = [
    ("meshes/rock", ProductKind::Mesh, &[Portable]),
    ("textures/all", ProductKind::Texture, &[Portable, Bc, Astc]),
    ("textures/astc", ProductKind::Texture, &[Portable, Astc]),
    ("textures/bc", ProductKind::Texture, &[Portable, Bc]),
    ("textures/portable", ProductKind::Texture, &[Portable]),
    (
        "textures/compressed-only",
        ProductKind::Texture,
        &[Bc, Astc],
    ),
];

fn bytes(name: &str, profile: Profile, revision: u8) -> Vec<u8> {
    format!("{name}:{}:{revision}", profile.name()).into_bytes()
}

/// Publish the mixed manifest at `path` and return its hash.
fn publish_mixed(server: &FakeServer, path: &str, generation: u64) -> ContentHash {
    let mut entries = Vec::new();
    for (name, kind, profiles) in NAMES {
        for &profile in profiles {
            let body = bytes(name, profile, 1);
            entries.push((name, kind, profile, server.put(&body), body.len() as u64));
        }
    }
    let hash = server.put(&manifest(generation, &entries));
    server.publish(path, 9, generation, hash);
    hash
}

fn hash(name: &str, profile: Profile) -> ContentHash {
    ContentHash::of(&bytes(name, profile, 1))
}

fn first_cooked(name: &str, profiles: &[Profile]) -> Option<ContentHash> {
    let (_, _, cooked) = NAMES.iter().find(|(entry, ..)| *entry == name)?;
    profiles
        .iter()
        .find(|profile| cooked.contains(profile))
        .map(|&profile| hash(name, profile))
}

/// Every offer (neither, ASTC, BC, both) with default and explicit preferences.
fn choices(generation: u64) -> Vec<(ProfileChoice, Vec<Profile>)> {
    let mut out = Vec::new();
    for (astc, bc) in [(false, false), (true, false), (false, true), (true, true)] {
        let default = ProfileChoice::new(generation, astc, bc, false, None);
        let expected = [(astc, Astc), (bc, Bc), (true, Portable)]
            .into_iter()
            .filter_map(|(on, profile)| on.then_some(profile))
            .collect();
        out.push((default, expected));
        let explicit = ProfileChoice::new(generation, astc, bc, false, Some(&[Bc, Bc, Astc, Bc]));
        let expected = [(bc, Bc), (astc, Astc), (true, Portable)]
            .into_iter()
            .filter_map(|(on, profile)| on.then_some(profile))
            .collect();
        out.push((explicit, expected));
    }
    out
}

#[test]
fn profile_choice_orders_enabled_formats_and_explicit_preferences() {
    for (choice, expected) in choices(3) {
        assert_eq!(choice.generation(), 3);
        assert_eq!(choice.textures(), expected, "{choice:?}");
        assert_eq!(choice.profiles(ProductKind::SpriteSheet), expected);
        assert_eq!(choice.profiles(ProductKind::Font), expected);
        assert_eq!(choice.profiles(ProductKind::Mesh), [Portable]);
        assert_eq!(choice.volumes(), [Portable], "sliced 3D BC is not offered");
    }
    let portable_first = ProfileChoice::new(1, true, true, false, Some(&[Portable, Astc]));
    assert_eq!(portable_first.textures(), [Portable, Astc]);
    let volumes = ProfileChoice::new(1, false, true, true, None);
    assert_eq!(volumes.volumes(), [Bc, Portable]);
}

#[test]
fn profile_choice_fetched_hashes_agree_with_resolution_on_a_mixed_manifest() {
    for (choice, _) in choices(1) {
        let server = FakeServer::default();
        let manifest_hash = publish_mixed(&server, "/head", 1);
        let mut client = DevClient::new(&server, BASE).unwrap();
        assert!(client.choose(&choice));
        let generation = block_on(client.poll()).unwrap().expect("publication");
        assert_eq!(generation.choice(), Some(&choice));
        let mut expected = vec![format!("/cas/{manifest_hash}")];
        for (name, kind, _) in NAMES {
            let profiles = choice.profiles(kind);
            let winner = first_cooked(name, profiles);
            let resolved = generation
                .resolve(name, profiles)
                .map(|entry| entry.product);
            assert_eq!(resolved, winner, "{name} under {choice:?}");
            if let Some(winner) = winner {
                expected.push(format!("/cas/{winner}"));
            }
        }
        let mut log = server.take_log();
        assert_eq!(log.remove(0), "/head");
        log.sort();
        expected.sort();
        assert_eq!(
            log, expected,
            "exactly one variant per name under {choice:?}"
        );
    }
}

#[test]
fn profile_choice_replacement_re_resolves_at_unchanged_head() {
    let server = FakeServer::default();
    let manifest_hash = publish_mixed(&server, "/head", 1);
    let mut client = DevClient::new(&server, BASE).unwrap();
    let astc = ProfileChoice::new(1, true, false, false, None);
    client.choose(&astc);
    let first = block_on(client.poll()).unwrap().unwrap();
    assert_eq!(
        first
            .resolve("textures/all", astc.textures())
            .unwrap()
            .profile,
        Astc
    );
    server.take_log();
    // The device answers nothing new: without a choice the client long-polls.
    server.publish("/head?after=1", 9, 1, manifest_hash);
    assert!(block_on(client.poll()).unwrap().is_none());
    server.take_log();

    let mut previous = first;
    for (generation, astc, bc) in [(2, false, true), (3, false, false), (4, false, false)] {
        let choice = ProfileChoice::new(generation, astc, bc, false, None);
        assert!(client.choose(&choice));
        let replaced = block_on(client.poll()).unwrap().expect("same HEAD again");
        assert_eq!(replaced.head(), previous.head());
        assert_eq!(replaced.choice(), Some(&choice));
        let log = server.take_log();
        assert_eq!(log[0], "/head", "a fresh initial poll");
        for (name, kind, _) in NAMES {
            let winner = first_cooked(name, choice.profiles(kind));
            let resolved = replaced
                .resolve(name, choice.profiles(kind))
                .map(|entry| entry.product);
            assert_eq!(resolved, winner);
            if let Some(winner) = winner {
                // Verified bytes already held are reused, not fetched again.
                let fetched = log.contains(&format!("/cas/{winner}"));
                let held = previous.product(&winner).is_some();
                assert_eq!(fetched, !held, "{name} in generation {generation}");
            }
        }
        assert!(!log.contains(&format!("/cas/{manifest_hash}")));
        previous = replaced;
    }
    let older = ProfileChoice::new(3, true, true, false, None);
    assert!(
        !client.choose(&older),
        "an older device generation cannot choose"
    );
    assert_eq!(client.choice().map(ProfileChoice::generation), Some(4));
}
