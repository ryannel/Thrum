//! WP24.3 on Metal: a publication missing what a reader needs is refused with the reader, the
//! logical name and the profiles tried, on local and remote sources, and the prior set stays.

use super::support::{
    BASE, DETAIL, Fixture, LEAF, MESH, ROW, Running, choice, config, gate, host, open, poll,
    remote, rows, store_path,
};
use thrum_asset::{AssetError, Head, Profile, Unavailable};
use thrum_asset_gpu::{CookedSource, RemoteFeed};
use thrum_test_support::{Gpu, Opened};
use wgpu::Features as F;

use Profile::{AppleAstc as Astc, DesktopBc as Bc, Portable};

#[derive(Clone, Copy)]
enum Kind {
    Local,
    Remote,
}

struct Case {
    removed: &'static [(&'static str, Option<Profile>)],
    reader: &'static str,
    name: &'static str,
    /// `None`: the device's whole texture order.
    attempts: Option<&'static [Profile]>,
}

const OMISSIONS: [Case; 5] = [
    Case {
        removed: &[(MESH, None)],
        reader: "mesh",
        name: MESH,
        attempts: Some(&[Portable]),
    },
    Case {
        removed: &[(BASE, None)],
        reader: "base colour",
        name: BASE,
        attempts: None,
    },
    Case {
        removed: &[(DETAIL, None)],
        reader: "detail normal",
        name: DETAIL,
        attempts: None,
    },
    Case {
        removed: &[(ROW, Some(Portable))],
        reader: "row opacity companion",
        name: ROW,
        attempts: Some(&[Portable]),
    },
    Case {
        removed: &[(LEAF, None)],
        reader: "lease",
        name: LEAF,
        attempts: None,
    },
];

/// A running source of either kind, publishing the fixture's next generation.
struct Fed {
    kind: Kind,
    fixture: Fixture,
    client: thrum_asset::DevClient<super::support::Served>,
    feed: Option<RemoteFeed>,
}

impl Fed {
    fn new(kind: Kind, name: &str, opened: &Opened) -> (Self, CookedSource) {
        let fixture = Fixture::new(name);
        let mut client = fixture.client();
        client.choose(&choice(opened, None));
        // The row checks opacity on its portable companion, which a compressed feed fetches
        // only when asked.
        client.retain_portable_texture(ROW);
        let (feed, source) = match kind {
            Kind::Local => (None, CookedSource::Store(store_path(&fixture))),
            Kind::Remote => {
                let (feed, source) = remote(poll(&mut client));
                (Some(feed), source)
            }
        };
        let fed = Self {
            kind,
            fixture,
            client,
            feed,
        };
        (fed, source)
    }

    /// Deliver a publication already written to the store.
    fn deliver(&mut self, head: Head) {
        if let Some(feed) = &self.feed {
            let generation = poll(&mut self.client);
            assert_eq!(generation.head(), head);
            assert!(feed.try_publish(generation));
        }
    }
}

fn start(gpu: &Gpu, kind: Kind, compressed: bool, name: &str) -> (Opened, Fed, Running) {
    let opened = open(gpu, 1, compressed, F::empty());
    let (fed, source) = Fed::new(kind, name, &opened);
    let row = rows(&opened, &source);
    let mut running = host(&opened, config(source, None), Some(row));
    running.until_drawn(1, fed.fixture.original.generation);
    (opened, fed, running)
}

/// Publish without the case's variants, and check the refusal and the retained prior set.
fn refuse(fed: &mut Fed, running: &mut Running, case: &Case, order: &[Profile]) -> String {
    let head = fed.fixture.publish_without(case.removed);
    fed.deliver(head);
    let report = running.until_failed(head.generation);
    let expected = Unavailable {
        reader: case.reader,
        name: case.name.to_owned(),
        attempts: case.attempts.unwrap_or(order).to_vec(),
    };
    assert_eq!(report, expected.to_string(), "the displayed report");
    assert_eq!(
        running.stats().unavailable.as_ref(),
        Some(&expected),
        "the typed error"
    );
    assert_retained(fed, running);
    report
}

fn assert_retained(fed: &Fed, running: &mut Running) {
    running.frames(3);
    let stats = running.stats();
    assert_eq!(
        stats.drawn,
        Some(fed.fixture.original.generation),
        "prior set live"
    );
    assert_eq!(stats.indexed_direct_draws, 1, "the placement still draws");
    drop(stats);
    let lent = running.lease.offered().expect("prior lease");
    assert_eq!(lent.generation, fed.fixture.original.generation);
}

fn omissions(kind: Kind, test: &str) {
    let Some(gpu) = gate(test) else {
        return;
    };
    let (_opened, mut fed, mut running) = start(&gpu, kind, true, test);
    let order = [Astc, Bc, Portable];
    for case in &OMISSIONS {
        let report = refuse(&mut fed, &mut running, case, &order);
        eprintln!("{:?} {}: {report}", fed.kind as u8, case.reader);
    }

    // Corrupt bytes under a valid name are a different failure, not an unavailable product.
    let before = running.stats().unavailable.clone();
    let head = fed
        .fixture
        .publish_replaced(BASE, Astc, b"these bytes are not a KTX2 texture");
    fed.deliver(head);
    let report = running.until_failed(head.generation);
    assert!(!report.contains("unavailable"), "{report}");
    assert!(
        report.contains("KTX2") || report.contains("malformed"),
        "{report}"
    );
    assert_eq!(
        running.stats().unavailable,
        before,
        "corruption is not a miss"
    );
    assert_retained(&fed, &mut running);

    if let Some(feed) = &fed.feed {
        // Bytes that do not match their content address never reach the loader.
        let hash = fed.fixture.cas.put(b"verified once").expect("product");
        let head = fed.fixture.publish_replaced(LEAF, Astc, b"verified once");
        fed.fixture.tampered.lock().expect("tamper").insert(hash);
        let error = pollster::block_on(fed.client.poll()).expect_err("refused fetch");
        assert!(matches!(error, AssetError::HashMismatch), "{error}");
        assert_eq!(
            feed.generation().map(|g| g.head().generation),
            Some(head.generation - 1)
        );
        assert_retained(&fed, &mut running);
    }

    // A complete publication still loads after every refusal.
    let head = fed.fixture.republish();
    fed.deliver(head);
    running.until_drawn_after_failures(1, head.generation);
}

pub(super) fn texture_profiles_errors_name_the_missing_product_from_a_local_store() {
    omissions(
        Kind::Local,
        "texture_profiles_errors_name_the_missing_product_from_a_local_store",
    );
}

pub(super) fn texture_profiles_errors_name_the_missing_product_from_a_remote_feed() {
    omissions(
        Kind::Remote,
        "texture_profiles_errors_name_the_missing_product_from_a_remote_feed",
    );
}

pub(super) fn texture_profiles_errors_refuse_a_compressed_only_texture_on_a_portable_device() {
    let test = "texture_profiles_errors_refuse_a_compressed_only_texture_on_a_portable_device";
    let Some(gpu) = gate(test) else {
        return;
    };
    for kind in [Kind::Local, Kind::Remote] {
        let (opened, mut fed, mut running) = start(&gpu, kind, false, test);
        assert!(
            !opened
                .device
                .features()
                .intersects(F::TEXTURE_COMPRESSION_ASTC | F::TEXTURE_COMPRESSION_BC)
        );
        let case = Case {
            removed: &[(BASE, Some(Portable))],
            reader: "base colour",
            name: BASE,
            attempts: Some(&[Portable]),
        };
        let report = refuse(&mut fed, &mut running, &case, &[Portable]);
        eprintln!("{:?} compressed-only: {report}", kind as u8);
    }
}
