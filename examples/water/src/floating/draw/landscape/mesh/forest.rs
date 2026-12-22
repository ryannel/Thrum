//! A small site-specific stand and banks of sedge. The views share the same
//! casters, with coarse sprays of needles away from the footpath.
use super::{Bed, Mesh, Seed, Site, Vec3, above, base, direction};

impl Mesh {
    fn bole(&mut self, base: Vec3, rise: Vec3, r: f32) {
        let s = self.vertices.len() as u32;
        for i in 0..6 {
            let n = direction(std::f32::consts::TAU / 6.0 * i as f32);
            let half = base + rise * 0.49;
            let c = Vec3::new(0.085, 0.055, 0.031);
            // Flare at the roots, then taper through the live crown.
            let foot = if i % 2 == 0 { 1.34 } else { 1.08 };
            self.point(base + n * r * foot, n, c * 0.32);
            self.point(base + rise * 0.08 + n * r * 0.81, n, c * 0.82);
            self.point(half + n * r * 0.57, n, c);
            self.point(base + rise, n, c * 0.57);
            let a = s + 4 * i;
            let b = s + 4 * ((i + 1) % 6);
            self.quad(a, b, b + 1, a + 1);
            self.quad(a + 1, b + 1, b + 2, a + 2);
            self.indices.extend([a + 2, b + 2, b + 3]);
        }
    }

    // Each near crown is instanced across the stand. Build a tapered
    // branch with two straight sections, then grow sprays from the same
    // centreline so that the tips never detach in silhouette or shadow.
    fn bough(&mut self, seed: &mut Seed, base: Vec3, tip: Vec3, side: Vec3, tint: Vec3) {
        let span = tip.distance(base);
        let mid = base.lerp(tip, 0.48) - Vec3::Y * span * 0.105;
        let out = side.cross(Vec3::Y);
        let up = (out + Vec3::Y).normalize();
        let wood = Vec3::new(0.048, 0.032, 0.017);
        let width = span * 0.031;
        for axis in [side, Vec3::Y] {
            let a = self.point(base - axis * width, up, wood * 0.6);
            self.point(base + axis * width, up, wood);
            self.point(mid + axis * width * 0.64, up, wood);
            self.point(mid - axis * width * 0.64, up, wood);
            self.point(tip, up, wood);
            self.quad(a, a + 1, a + 2, a + 3);
            self.indices.extend([a + 2, a + 3, a + 4]);
        }

        // Short upper branches carry fewer shoots.
        let sprays = if span < 0.5 {
            6
        } else if span < 1.0 {
            12
        } else {
            16
        };
        for i in 0..sprays {
            // Alternating shoots emerge from the two sections of the
            // branch. Their ends turn back toward the sky as they grow.
            let t = (i as f32 + seed.next()) / sprays as f32;
            let root = if t < 0.48 {
                base.lerp(mid, t / 0.48)
            } else {
                mid.lerp(tip, (t - 0.48) / 0.52)
            };
            let lateral = if i % 2 == 0 { side } else { -side };
            let length = span * (0.74 - t * 0.39) * seed.between(0.74, 1.1);
            let growth = lateral * seed.between(0.4, 0.83)
                + out * 0.42
                + Vec3::Y * (seed.between(-0.86, 0.05) + 0.13 * t);
            let normal = (up + lateral * 0.78).normalize();
            let across = growth.cross(normal).normalize_or_zero() * length;
            let leaf = tint * seed.between(0.81, 1.28);
            let axis = growth * length;
            let lift = Vec3::Y * length;
            let start = self.point(root, up, leaf * 0.45);
            // The pairs of buds share their bases with the spine. Keep a
            // continuous strip from the wood out to the terminal shoot.
            let whorls = if length < 0.24 { 1 } else { 2 };
            let mut previous = start;
            for j in 0..whorls {
                let t = (j as f32 + seed.between(0.34, 0.68)) / whorls as f32;
                let origin =
                    root + axis * (0.05 + 0.67 * t) - lift * (0.062 - 0.2 * (t - 0.5).powi(2));
                let reach = 0.65 - 0.33 * t;
                let edge = (across + lift * seed.between(-0.74, 0.74)) * (0.111 - 0.019 * t);
                let base = self.point(origin - edge, normal, leaf * (0.54 + 0.38 * t));
                self.point(origin + edge + axis * 0.042, up, leaf * (0.72 + 0.35 * t));
                if previous == start {
                    self.indices.extend([start, base, base + 1]);
                } else {
                    self.quad(previous, previous + 1, base + 1, base);
                }
                for sign in [-1., 1.] {
                    let tip = origin
                        + axis * reach * seed.between(0.72, 1.08)
                        + across * sign * reach * seed.between(0.29, 0.79)
                        + lift * reach * seed.between(-0.33, 0.37);
                    let face =
                        (normal + lateral * sign * 0.56 + Vec3::Y * seed.between(-0.57, 0.32))
                            .normalize();
                    let b = self.point(tip, face, leaf * seed.between(1., 1.4));
                    self.indices.extend([base, base + 1, b]);
                }
                previous = base;
            }
            let end = root + axis + lift * seed.between(0.02, 0.1);
            let terminal = self.point(end, normal, leaf * 1.22);
            self.indices.extend([previous, previous + 1, terminal]);
        }
    }

    pub(super) fn pine(&mut self, seed: &mut Seed, p: Vec3, h: f32, fine: bool) {
        let axis = (Vec3::Y + seed.radial() * seed.between(0.005, 0.058)) * h;
        let width = h * seed.between(0.135, if fine { 0.23 } else { 0.235 });
        let exposed = seed.between(0.15, 0.43);
        let root = p - Vec3::Y * 0.19;
        self.bole(root, axis, h * seed.between(0.011, 0.019));
        let crown = Vec3::new(0.036, 0.104, -0.064)
            .lerp(Vec3::new(0.108, 0.145, -0.041), seed.next().powi(3))
            * seed.between(0.71, 1.15);
        let count = if fine { 92 } else { 40 };
        let phase = seed.angle();
        for j in 0..count {
            let unit = (j as f32 + seed.next() * 0.8) / count as f32;
            let pos = root + axis * (exposed + unit * (1.0 - exposed));
            let out = direction(phase + 2.39996 * j as f32 + seed.between(-0.4, 0.4));
            let side = Vec3::Y.cross(out);
            let broad = (1.0 - unit.powf(1.38)).max(0.025);
            let spread = width * broad * seed.between(0.6, 1.07);
            let drop = seed.between(-0.39, 0.19) + unit * 0.54;
            let tint = crown * seed.between(0.57, 1.07) * (0.71 + unit * 0.55);
            let tip = pos + (out + Vec3::Y * drop) * spread;
            if fine {
                self.bough(seed, pos, tip, side, tint);
                continue;
            }
            let n = (out + Vec3::Y * 0.88).normalize();
            let skirt = width * (0.14 + 0.86 * broad);
            let fin = skirt * 0.46;
            let mid = pos.lerp(tip, 0.46) - Vec3::Y * spread * 0.125;
            let heel = pos + axis * (0.026 + 0.04 * broad);
            self.triangle([heel, mid - side * fin, tip], n, tint);
            self.triangle([pos, mid + side * fin, tip], n, tint * 0.82);
            for k in 0..2 {
                let t = 0.15 + 0.78 * (k as f32 + seed.next()) * 0.5;
                let origin = pos.lerp(tip, t);
                let lateral = side * if k % 2 == 0 { 1.0 } else { -1.0 };
                let delta = (lateral * seed.between(0.18, 0.44)
                    + out * seed.between(0.1, 0.3)
                    + Vec3::Y * seed.between(-0.55, 0.08))
                    * (1.16 - 0.64 * t)
                    * skirt;
                let end = origin + delta;
                let base = origin - out * (skirt * 0.23) - Vec3::Y * (0.12 * spread);
                let top = origin + Vec3::Y * seed.between(0.13, 0.35) * skirt;
                let leaf = tint * seed.between(0.78, 1.37);
                let normal = (n + lateral * seed.between(0.46, 1.25)).normalize();
                let a = self.point(base, n, leaf * 0.59);
                self.point(top, normal, leaf);
                self.point(end, normal, leaf * 1.52);
                self.indices.extend([a, a + 1, a + 2]);
            }
        }
    }

    pub(super) fn sedge(&mut self, seed: &mut Seed) {
        let c = Vec3::new(0.113, 0.186, -0.042)
            .lerp(Vec3::new(0.31, 0.244, -0.092), seed.next().powi(3))
            * seed.between(0.68, 1.14);
        for _ in 0..10 {
            let out = seed.radial();
            let side = Vec3::Y.cross(out);
            let base = out * seed.between(0.04, 0.28);
            let h = seed.between(0.55, 1.35);
            let tilt = seed.between(0.17, 0.91);
            let blade = c * seed.between(0.73, 1.37);
            let width = seed.between(0.014, 0.039) * h;
            let twist = seed.between(-0.88, 0.88);
            // Each blade starts almost upright. Integrate the inclination
            // along the leaf so the outer leaves arc back towards the bank.
            let parts = 6;
            let mut centre = base;
            let mut a = 0;
            for k in 0..=parts {
                let t = k as f32 / parts as f32;
                let angle = |s: f32| tilt * (0.18 + s * (0.8 + s * 1.23));
                if k > 0 {
                    let (u, v) = angle(t - 0.5 / parts as f32).sin_cos();
                    centre += (Vec3::Y * v + out * u) * (h / parts as f32);
                }
                let (u, v) = angle(t).sin_cos();
                let radial = Vec3::Y * u - out * v;
                let (s, c) = (twist * t).sin_cos();
                let n = radial * c - side * s;
                let across = side * c + radial * s;
                let colour = blade * (0.29 + t * (1.66 - t * 0.48));
                if k == parts {
                    let tip = self.point(centre, n, colour);
                    self.indices.extend([a, a + 1, tip]);
                } else {
                    let cross = across * width * (1.0 - t * t);
                    let fold = across * (0.32 - 0.18 * t);
                    let b = self.point(centre - cross, (n - fold).normalize(), colour);
                    self.point(centre + cross, (n + fold).normalize(), colour);
                    if k > 0 {
                        self.quad(a, a + 1, b + 1, b);
                    }
                    a = b;
                }
            }
        }
    }

    fn reed(&mut self, seed: &mut Seed, p: Vec3, size: f32) {
        let c = Vec3::new(0.113, 0.186, -0.042)
            .lerp(Vec3::new(0.31, 0.244, -0.092), seed.next().powi(3))
            * seed.between(0.68, 1.14);
        for _ in 0..10 {
            let out = seed.radial();
            let side = Vec3::Y.cross(out);
            let base = p + out * size * seed.between(0.04, 0.47) - Vec3::Y * 0.043;
            let h = size * seed.between(0.55, 1.45);
            let tilt = seed.between(0.17, 0.91);
            let tip = base + (Vec3::Y * (1.0 - tilt * tilt * 0.61) + out * tilt) * h;
            let mid = base + (Vec3::Y * 0.47 + out * tilt * 0.31) * h;
            let n = (Vec3::Y * 0.53 + out).normalize();
            let blade = c * seed.between(0.73, 1.37);
            let midwidth = side * seed.between(0.021, 0.067) * h;
            let a = self.point(base - midwidth, n, blade * 0.31);
            self.point(base + midwidth, n, blade * 0.31);
            self.point(mid + midwidth, n, blade);
            self.point(mid - midwidth, n, blade);
            self.point(tip, n, blade * 1.6);
            self.quad(a, a + 1, a + 2, a + 3);
            self.indices.extend([a + 3, a + 2, a + 4]);
        }
    }

    pub(super) fn woodland(&mut self, site: Site, bed: &Bed) {
        let mut seed = Seed(9178);
        let (origin, step, [w, h]) = bed.lattice();
        let trees = match site {
            Site::River => 372,
            Site::Valley(_) => 1890,
            Site::Lake => 758,
            Site::Sea | Site::Reef(_) => 164,
        };
        for _ in 0..trees {
            let x = (origin[0] as f32 + step as f32 * w as f32 * seed.next()).min(88.0);
            let z = origin[1] as f32 + step as f32 * h as f32 * seed.next();
            let Some(p) = base(bed, x, z) else {
                continue;
            };
            let y = above(site, p);
            if y < 0.44 || y > 14.1 || (site.ocean() && y < 1.6) {
                continue;
            }
            if matches!(site, Site::Valley(_)) {
                let steep = [Vec3::X, Vec3::Z].iter().any(|axis| {
                    let up = p + 0.44 * *axis;
                    let down = p - 0.44 * *axis;
                    let a = base(bed, up.x, up.z).unwrap_or(p);
                    let b = base(bed, down.x, down.z).unwrap_or(p);
                    (a.y - b.y).abs() > 0.91
                });
                if steep {
                    continue;
                }
            }
            let mut tall = seed.between(2.4, 10.8) * (0.92 + 0.21 * (x * 0.36 - z * 0.42).sin());
            let mut growth = Seed(seed.0);
            let along = if matches!(site, Site::Valley(_)) {
                65.
            } else {
                30.
            };
            let fine = z.abs() < along && (x - site.bank(f64::from(z)) as f32).abs() < 27.;
            // Keep the entire crown, including its lean, clear of the
            // walking corridor. On a meander the bank can be well west of
            // the origin, and the crossing reaches both banks.
            let clearance = 1.42 + super::stand::CROWN_REACH * tall;
            if z.abs()
                < if matches!(site, Site::Valley(_)) {
                    49.
                } else {
                    19.0
                }
                && [-2.0_f32, 0.0, 2.0].iter().any(|offset| {
                    let at = f64::from(z + offset);
                    let shore = site.bank(at) as f32;
                    (x - shore).abs() < clearance
                        || (site.river()
                            && (-4.0..8.0).contains(&z)
                            && (x - shore - 2.0 * site.radius(at) as f32).abs() < clearance)
                })
            {
                continue;
            }
            if self.weather_trail {
                // Leave a footpath from the lookout to the foreshore.
                let path = site.bank(f64::from(z)) as f32
                    - 0.6
                    - 13.0 * ((11.0 + z) / 20.0).clamp(0.0, 1.0).powi(2);
                if (x - path).abs() < clearance && z.abs() < 15.0 {
                    continue;
                }
                // The lookout is a clearing. A low stand continues through
                // the glacial saddle to give the distant ridges scale.
                if site == Site::Lake {
                    if (-18.0..8.0).contains(&x) && (-12.0..17.0).contains(&z) {
                        continue;
                    }
                    if x > 0.0 {
                        let valley = (0.6 * x + 0.8 * z).abs();
                        tall *= 0.29 + 0.71 * ((valley - 0.31 * x) / 18.0).clamp(0.0, 1.0);
                    }
                }
            }
            self.plants
                .push(super::stand::Plant::pine(p, tall, &mut growth, fine));
        }
        for _ in 0..2650 {
            let z = if matches!(site, Site::Valley(_)) {
                seed.between(-61., 52.)
            } else {
                seed.between(-27.0, 19.)
            };
            let left = site.bank(f64::from(z)) as f32;
            let bank = if site.river() && seed.next() < 0.5 {
                left + 2.0 * site.radius(f64::from(z)) as f32
            } else {
                left
            };
            let x = bank + seed.between(-5.4, 4.7);
            let Some(p) = base(bed, x, z) else {
                continue;
            };
            let y = above(site, p);
            if y < (if site.ocean() { 0.4 } else { -0.05 }) || y > 1.82 {
                continue;
            }
            let patch = 0.46 * (0.75 * x + 1.6 * z).sin()
                + 0.38 * (1.4 * x - z * 0.24).sin()
                + 0.22 * (x * 4.6 + z * 2.08).sin();
            if patch < -0.37 || (y < 0.16 && patch < 0.39) {
                continue;
            }
            let r = seed.between(0.13, 0.35) * (1.0 + patch * 0.62);
            for _ in 0..3 {
                let q = p + seed.radial() * (0.31 * seed.next());
                if let Some(q) = base(bed, q.x, q.z) {
                    if site.river() {
                        // Preserve the bank survey as leaf detail changes.
                        // Each reed used two colour draws and six per blade.
                        let mut tuft = Seed(seed.0);
                        for _ in 0..(2 + 6 * 10) {
                            seed.next();
                        }
                        self.plants
                            .push(super::stand::Plant::sedge(q, r, &mut tuft));
                    } else {
                        self.reed(&mut seed, q, r);
                    }
                }
            }
        }
    }
}
