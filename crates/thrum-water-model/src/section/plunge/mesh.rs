//! Material points on the free boundary. Redistribute by cubic Hermite
//! arclength interpolation so compression at the crest cannot exhaust the
//! panels available to the jet. Carry potential, not a resampled velocity.
//! The fourth difference damps unresolved grid-scale oscillation. Removing
//! the constant volume error is the closed-tank mass constraint.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Node {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) p: f64,
}
impl Node {
    pub(super) fn new(x: f64, y: f64, p: f64) -> Self {
        Self { x, y, p }
    }
    pub(super) fn add(self, v: Self, t: f64) -> Self {
        Node::new(self.x + t * v.x, self.y + t * v.y, self.p + t * v.p)
    }
    pub(super) fn ds(self, e: Self) -> f64 {
        ((self.x - e.x).powi(2) + (self.y - e.y).powi(2)).sqrt()
    }
    pub(super) fn area(nodes: &[Self]) -> f64 {
        nodes
            .windows(2)
            .map(|p| f64::midpoint(p[0].y, p[1].y) * (p[1].x - p[0].x))
            .sum()
    }
}
pub(super) fn remesh(a: &[Node], smooth: f64, volume: f64) -> Vec<Node> {
    let f = a.len() - 1;
    let mut s = vec![0.0; f + 1];
    for (i, p) in a.windows(2).enumerate() {
        s[i + 1] = s[i] + p[1].ds(p[0]);
    }
    let n = f;
    let mut i = 0;
    let mut b = Vec::with_capacity(n + 1);
    for j in 0..=n {
        let goal = s[f] * (j as f64 / n as f64);
        while i + 1 < f && s[i + 1] < goal {
            i += 1;
        }
        let ds = s[i + 1] - s[i];
        let t = (goal - s[i]) / ds;
        let c = i.saturating_sub(1);
        let e = (i + 2).min(f);
        let g = a[i + 1].add(a[c], -1.);
        let h = a[e].add(a[i], -1.);
        let point = a[i]
            .add(a[i + 1].add(a[i], -1.0), t * t * (3. - 2. * t))
            .add(g, ds * t * (1. - t).powi(2) / (s[i + 1] - s[c]))
            .add(h, -ds * t * t * (1. - t) / (s[e] - s[i]));
        b.push(point);
    }
    let mut out = b.clone();
    for j in 2..n - 1 {
        let diff = b[j - 2]
            .add(b[j - 1], -4.)
            .add(b[j], 6.)
            .add(b[j + 1], -4.)
            .add(b[j + 2], 1.);
        out[j] = b[j].add(diff, -smooth / 16.);
    }
    let correction = (volume - Node::area(&out)) / (out[n].x - out[0].x);
    for q in &mut out {
        q.y += correction;
    }
    out
}
