//! First liquid contact changes the topology of the free boundary.
//! Test the underside of the jet, not just the foremost particle. The
//! lowest particle moves back from the leading edge as the lip turns.
use super::Node;
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Contact {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) u: f64,
    pub(super) drop: f64,
    pub(super) span: f64,
    // Outermost material stations of the two branches at contact.
    pub(super) stations: [f64; 2],
}
// Within one panel spacing the two potential boundaries become poorly
// conditioned. Sweep the last resolved velocities to contact, solving
// cross(P(t) - A(t), B(t) - A(t)) = 0 for each candidate moving edge.
// The negative derivative at the first root is closure. Test the material
// coordinate too, since an infinite tangent can be hit one panel too early.
fn intersection(a: Node, b: Node, va: Node, vb: Node, limit: f64) -> Option<(f64, f64)> {
    let cross = |a: Node, b: Node| a.y * b.x - a.x * b.y;
    let c = cross(a, b);
    let s = cross(va, b) + cross(a, vb);
    let r = cross(va, vb);
    let disc = s * s - 4. * r * c;
    if disc <= 0. {
        return None;
    }
    let time = if s < 0. {
        2. * c / (disc.sqrt() - s)
    } else {
        (-s - disc.sqrt()) / (2. * r)
    };
    if !(0.0..=limit).contains(&time) {
        return None;
    }
    let e = b.add(vb, time);
    let p = a.add(va, time);
    let w = (p.x * e.x + p.y * e.y) / (e.x * e.x + e.y * e.y);
    (0.0..=1.).contains(&w).then_some((time, w))
}

pub(super) fn impact(a: &[Node], v: &[Node], dx: f64, dt: f64) -> Option<(f64, Contact)> {
    let mut i = 1;
    let mut strike = None;
    // At most two output intervals of extrapolation, and only while a
    // regular step would bring the two branches within one cell.
    let mut limit = 2. * dt;
    while i + 1 < a.len() {
        if a[i + 1].x >= a[i].x {
            i += 1;
            continue;
        }
        let lip = i;
        while i + 1 < a.len() && a[i + 1].x < a[i].x {
            i += 1;
        }
        if a[lip].x - a[i].x < dx {
            continue;
        }
        for k in lip..i {
            for j in i.max(k + 4)..a.len() - 1 {
                let offset = a[k].add(a[j], -1.);
                let edge = a[j + 1].add(a[j], -1.);
                let relative = v[k].add(v[j], -1.);
                let shear = v[j + 1].add(v[j], -1.);
                let Some((time, w)) = intersection(offset, edge, relative, shear, limit) else {
                    continue;
                };
                let drop = w * shear.y - relative.y;
                let e = edge.add(shear, time);
                let approach = (drop * e.x + (relative.x - w * shear.x) * e.y) / e.x.hypot(e.y);
                if drop <= 0. || (time - dt) * approach > dx {
                    continue;
                }
                let p = a[k].add(v[k], time);
                let span = p.x - a[i].add(v[i], time).x;
                if span <= dx {
                    continue;
                }
                limit = time;
                strike = Some((
                    time,
                    Contact {
                        x: p.x,
                        y: p.y,
                        u: v[k].x,
                        drop,
                        span,
                        stations: [k as f64 * dx, (j + 1) as f64 * dx],
                    },
                ));
            }
        }
    }
    strike
}

// Integrate the unresolved fraction without redistributing the panels.
// The uniform correction conserves signed area and moves both colliding
// points by exactly the same amount.
pub(super) fn travel(top: &mut [Node], velocity: &[Node], dt: f64) -> f64 {
    let area = Node::area(top);
    for (p, &v) in top.iter_mut().zip(velocity) {
        *p = p.add(v, dt);
    }
    let shift = (area - Node::area(top)) / (top[top.len() - 1].x - top[0].x);
    for p in top {
        p.y += shift;
    }
    shift
}

pub(super) fn normals(top: &[Node], v: &[Node]) -> Vec<f64> {
    top.windows(2)
        .zip(v.windows(2))
        .map(|(p, u)| {
            let d = p[1].add(p[0], -1.);
            let mean = u[0].add(u[1], 1.);
            0.5 * (d.x * mean.y - d.y * mean.x) / d.x.hypot(d.y).max(1.0e-12)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swept_contact_lies_on_the_moving_segment() {
        let p = |x, y| Node::new(x, y, 0.);
        // At t = 0.04 s, both points are (0.25, 0.02) on the tilted edge.
        let args = [p(0.13, 0.22), p(0.5, 0.), p(3., -5.), p(0., 1.)];
        let [a, b, v, w] = args;
        let (time, fraction) = intersection(a, b, v, w, 0.06).unwrap();
        assert!((time - 0.04).abs() < 1e-12);
        assert!((fraction - 0.5).abs() < 1e-12);
        assert!(intersection(a, b, v, w, 0.039).is_none());
        assert!(intersection(p(0.8, 0.22), b, v, w, 0.1).is_none());
        assert!(intersection(a, b, p(0., 1.), w, 0.1).is_none());
    }
    #[test]
    fn volume_is_conserved_through_the_last_fractional_step() {
        let mut top =
            [(0., 0.), (0.7, 1.), (0.4, 0.25), (1.2, 0.)].map(|(x, y)| Node::new(x, y, 0.));
        let v = [(0., 0.1), (2., -0.7), (1., -3.), (0., 0.2)].map(|(x, y)| Node::new(x, y, 0.));
        let area = Node::area(&top);
        travel(&mut top, &v, 0.02);
        assert!((Node::area(&top) - area).abs() < 1e-13);
    }
}
