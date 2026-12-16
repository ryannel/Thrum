//! Normal velocity of a single-valued fluid domain, including overturned
//! surfaces. For clockwise arclength s, q = u - i v and t = dz/ds,
//! q t = T - i N. On the free boundary T = dφ/ds is known. On the solid
//! wall N = 0. Take the missing component of the interior Cauchy limit
//! q_i t_i = i t_i / π PV ∮ q dz/(z-z_i) on each panel. Its second-kind
//! system has one real unknown per panel. No grid of interior velocities.
use super::{G, Node};
use std::f64::consts::PI;
#[derive(Clone, Copy, Default)]
struct Panel {
    x: f64,
    y: f64,
    tx: f64,
    ty: f64,
    ds: f64,
    q: f64,
}
impl Panel {
    fn new(a: Node, b: Node) -> Self {
        let ds = a.ds(b);
        Self {
            x: f64::midpoint(a.x, b.x),
            y: f64::midpoint(a.y, b.y),
            tx: (b.x - a.x) / ds,
            ty: (b.y - a.y) / ds,
            ds,
            q: (b.p - a.p) / ds,
        }
    }
}
pub(super) struct Tank {
    bed: Vec<Node>,
    // Normal speed on free panels, tangential speed on the walls.
    pub(super) u: Vec<f64>,
    mat: Vec<f64>,
    pub(super) resid: f64,
    wall: usize,
    steps: usize,
}
impl Tank {
    pub(super) fn new(bed: Vec<Node>, wall: usize) -> Self {
        Self {
            bed,
            u: vec![],
            mat: vec![],
            wall,
            resid: 0.0,
            steps: 8,
        }
    }
    pub(super) fn solve(&mut self, top: &[Node]) -> Vec<Node> {
        let f = top.len() - 1;
        let mut surface = top.to_vec();
        let ends = |a: Node, b: Node| {
            let wall = self.wall;
            (1..wall).map(move |j| a.add(b.add(a, -1.0), j as f64 / wall as f64))
        };
        surface.extend(ends(top[f], self.bed[self.bed.len() - 1]));
        surface.extend(self.bed.iter().rev());
        surface.extend(ends(self.bed[0], top[0]));
        surface.push(top[0]);
        let all = surface;
        let panels: Vec<_> = all.windows(2).map(|p| Panel::new(p[0], p[1])).collect();
        let n = panels.len();
        let mut rhs = vec![0.0; n];
        let cold = self.u.is_empty();
        self.u.resize(n, 0.0);
        self.mat.resize(n * n, 0.0);
        for (i, p) in panels.iter().enumerate() {
            let row = &mut self.mat[i * n..(i + 1) * n];
            let block = if !cold && i >= f + self.wall && i < n - self.wall {
                f + self.wall
            } else {
                n
            };
            for (j, q) in panels.iter().enumerate() {
                if i == j || (j >= block && j < n - self.wall) {
                    continue;
                }
                let x = q.x - p.x;
                let y = q.y - p.y;
                let s = q.ds / (PI * (x * x + y * y));
                let k = (p.tx * x + p.ty * y) * s;
                let b = (p.ty * x - p.tx * y) * s;
                if i < f {
                    if j < f {
                        rhs[i] -= k * q.q;
                        row[j] = -b;
                    } else {
                        row[j] = -k;
                    }
                } else if j < f {
                    rhs[i] -= b * q.q;
                    row[j] = k;
                } else {
                    row[j] = -b;
                }
            }
            if i > 0 && i + 1 < f {
                // Midpoint limit of the smooth part after subtracting the pole.
                let (l, r) = (panels[i - 1], panels[i + 1]);
                let angle = 0.5 * (p.tx * (r.ty - l.ty) - p.ty * (r.tx - l.tx));
                row[i] = 0.5 * angle / PI;
                rhs[i] -= (0.5 * (r.q - l.q) + p.q * 0.25 * (r.ds - l.ds) / p.ds) / PI;
            }
        }
        // The solid-to-solid block remains fixed. Warm-start the solve from
        // the preceding half step. A bad residual rejects the prepared run.
        let mut z = vec![0.0; n];
        for _ in 0..if cold { self.steps * 4 } else { self.steps } {
            let mut err: f64 = 0.0;
            for (i, row) in self.mat.chunks_exact(n).enumerate() {
                let mut a = [0.0; 4];
                let len = n / 4 * 4;
                for (v, w) in row.as_chunks::<4>().0.iter().zip(self.u.as_chunks::<4>().0) {
                    for j in 0..4 {
                        a[j] += v[j] * w[j];
                    }
                }
                let mut value = rhs[i] + a.iter().sum::<f64>();
                for (v, w) in row[len..].iter().zip(&self.u[len..]) {
                    value += v * w;
                }
                let d = value - self.u[i];
                err = err.max(d.abs());
                z[i] = self.u[i] + 0.76 * d;
            }
            std::mem::swap(&mut z, &mut self.u);
            self.resid = err;
            if err < 0.00005 {
                break;
            }
        }
        let last: Vec<_> = (0..f)
            .map(|i| {
                let p = panels[i];
                let normal = self.u[i];
                (p.tx * p.q - p.ty * normal, p.ty * p.q + p.tx * normal)
            })
            .collect();
        // Material kinematic condition and Bernoulli at atmospheric pressure:
        // dX/dt = velocity and dφ/dt = |velocity|² / 2 - gη.
        (0..=f)
            .map(|i| {
                let (u, w) = if i == 0 || i == f {
                    (0.0, last[i.min(f - 1)].1)
                } else {
                    let (a, b) = (last[i - 1], last[i]);
                    (f64::midpoint(a.0, b.0), f64::midpoint(a.1, b.1))
                };
                Node::new(u, w, f64::midpoint(u * u, w * w) - G * top[i].y)
            })
            .collect()
    }
}
