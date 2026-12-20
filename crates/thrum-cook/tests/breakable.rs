use glam::DVec3;
use serde_json::{Value, json};
use thrum_asset::{ProductBytes, breakable::Breakable};
use thrum_cook::{
    Cas, Durability,
    breakable::{BreakableReport, cook_breakable},
};

fn node(name: &str, center: [f32; 3], size: [f32; 3], density: u32) -> Value {
    json!({"name":name,"center":center,"size":size,"density":density})
}
fn bond(a: &str, b: &str) -> Value {
    json!({"pieces":[a,b],"strength":75})
}

fn cook(
    nodes: &[Value],
    links: &[Value],
) -> Result<(BreakableReport, ProductBytes), thrum_cook::CookError> {
    let dir = thrum_test_support::Scratch::new("breakable");
    let store = Cas::open(dir.join("store"), Durability::Process)?;
    let path = dir.join("model.json");
    std::fs::write(&path, json!(nodes).to_string())?;
    std::fs::write(path.with_extension("bonds.json"), json!(links).to_string())?;
    let report = cook_breakable(&store, &path)?;
    let bytes = store.store().map(&report.product)?;
    report.product.verify(&bytes)?;
    Ok((report, ProductBytes::copy_from(&bytes)))
}

fn prove(mut nodes: Vec<Value>, mut links: Vec<Value>, mass: f64, center: DVec3) {
    let (report, bytes) = cook(&nodes, &links).expect("cook");
    assert_eq!(&*bytes, &*cook(&nodes, &links).expect("repeat").1);
    nodes.reverse();
    links.reverse();
    for link in &mut links {
        link["pieces"].as_array_mut().expect("pair").reverse();
    }
    let (again, reordered) = cook(&nodes, &links).expect("reorder");
    assert_eq!(report.pieces, again.pieces);
    assert_eq!(&*bytes, &*reordered);
    let view = Breakable::open(&bytes).expect("runtime");
    assert_eq!(view.pieces().len(), nodes.len());
    assert_eq!(view.bonds().len(), links.len());
    assert!(report.isolated.is_empty(), "{:?}", report.isolated);
    let mut total = 0.;
    let mut moment = DVec3::ZERO;
    for (i, (name, p)) in view.pieces().enumerate() {
        assert_eq!(name, report.pieces[i]);
        let src = nodes
            .iter()
            .find(|n| n["name"] == name)
            .expect("piece identity");
        assert_eq!(json!(p.center), src["center"]);
        assert_eq!(json!(p.half.map(|x| 2. * x)), src["size"]);
        total += p.mass;
        moment += DVec3::from(p.center.map(f64::from)) * p.mass;
    }
    assert!((total / mass - 1.).abs() <= 0.0001);
    assert!((moment / total - center).length() <= 0.0001);
    for (i, b) in view.bonds().iter().enumerate() {
        let pair = b.pieces.map(|j| report.pieces[j as usize].as_str());
        assert_eq!(pair, report.bonds[i]);
        assert!(links.contains(&bond(pair[1], pair[0])) || links.contains(&bond(pair[0], pair[1])));
        assert!((b.strength - 75.).abs() < 1e-10);
        let area = if pair[0].starts_with("plank") && pair[1].starts_with("plank") {
            0.5
        } else if pair[0].starts_with("block") {
            0.25
        } else {
            1.
        };
        assert!((b.area - area).abs() < 1e-10);
    }
    assert!(Breakable::open(&ProductBytes::copy_from(&bytes[..bytes.len() - 1])).is_err());
}

#[test]
fn wall() {
    let mut nodes = vec![];
    let mut links = vec![];
    for y in 0..2_i16 {
        for x in 0..3_i16 {
            let name = format!("block{x}{y}");
            nodes.push(node(
                &name,
                [f32::from(x) + 0.5, f32::from(y) + 0.5, 0.],
                [1., 1., 0.25],
                2000,
            ));
            if x > 0 {
                links.push(bond(&name, &format!("block{}{y}", x - 1)));
            }
            if y > 0 {
                links.push(bond(&name, &format!("block{x}0")));
            }
        }
    }
    prove(
        nodes,
        links,
        3. * 2. * 0.25 * 2000.,
        DVec3::new(1.5, 1., 0.),
    );
}

#[test]
fn bridge() {
    let mut nodes = vec![
        node("west", [-1.75, 0.5, 0.], [0.5, 1., 2.], 1000),
        node("east", [1.75, 0.5, 0.], [0.5, 1., 2.], 1000),
    ];
    let mut links = vec![bond("west", "plank0"), bond("east", "plank3")];
    for i in 0..4_i16 {
        let name = format!("plank{i}");
        nodes.push(node(
            &name,
            [f32::from(i) - 1.5, 1.125, 0.],
            [1., 0.25, 2.],
            500,
        ));
        if i > 0 {
            links.push(bond(&name, &format!("plank{}", i - 1)));
        }
    }
    // Intact 4 × 2 × 0.25 deck over two one-cubic-metre piers.
    prove(
        nodes,
        links,
        3000.,
        DVec3::new(0., (1000. * 1.125 + 2000. * 0.5) / 3000., 0.),
    );
}

#[test]
fn contact_limit_and_named_refusals() {
    let a = node("left", [0.; 3], [1.; 3], 1);
    let right = |x| node("right", [x, 0., 0.], [1.; 3], 1);
    let limit = 1. + 1. / 64.;
    let pair = [a.clone(), right(limit)];
    let links = [bond("left", "right")];
    assert!(cook(&pair, &links).is_ok());
    let loose = cook(&pair, &[]).expect("unbonded").0;
    assert_eq!(loose.isolated, ["left", "right"]);
    let refuse = |nodes: &[Value], edges: &[Value], reason: &str, name: &str| {
        let error = cook(nodes, edges).expect_err("invalid source").to_string();
        assert!(error.contains(reason) && error.contains(name), "{error}");
    };
    refuse(&pair, &[bond("left", "lost")], "unknown", "lost");
    refuse(&pair, &[bond("left", "left")], "self", "left");
    refuse(
        &pair,
        &[links[0].clone(), bond("right", "left")],
        "duplicate bond",
        "right",
    );
    refuse(
        &[a.clone(), right(limit + 0.001)],
        &links,
        "contact tolerance",
        "right",
    );
    refuse(&[a.clone(), a], &[], "duplicate piece", "left");
    refuse(
        &[node("flat", [0.; 3], [1., 0., 1.], 1)],
        &[],
        "volume",
        "flat",
    );
}
