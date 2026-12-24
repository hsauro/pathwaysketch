//! Points, boxes and cubic curves. y points down, units are pixels.

use std::ops::{Add, Mul, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct P {
    pub x: f64,
    pub y: f64,
}

pub fn p(x: f64, y: f64) -> P {
    P { x, y }
}

impl Add for P {
    type Output = P;
    fn add(self, o: P) -> P {
        p(self.x + o.x, self.y + o.y)
    }
}
impl Sub for P {
    type Output = P;
    fn sub(self, o: P) -> P {
        p(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f64> for P {
    type Output = P;
    fn mul(self, k: f64) -> P {
        p(self.x * k, self.y * k)
    }
}

impl P {
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn dot(self, o: P) -> f64 {
        self.x * o.x + self.y * o.y
    }
    /// Unit vector, or `fallback` for a (nearly) zero vector.
    pub fn unit_or(self, fallback: P) -> P {
        let l = self.len();
        if l < 1e-6 { fallback } else { self * (1.0 / l) }
    }
    /// The normal that points right for a downward vector, up for a rightward one.
    pub fn normal(self) -> P {
        p(self.y, -self.x)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub c: P,
    pub hw: f64,
    pub hh: f64,
}

impl Rect {
    pub fn grow(self, d: f64) -> Rect {
        Rect { c: self.c, hw: self.hw + d, hh: self.hh + d }
    }
    pub fn contains(&self, q: P) -> bool {
        (q.x - self.c.x).abs() < self.hw && (q.y - self.c.y).abs() < self.hh
    }
    /// Penetration depth of two boxes, 0 if they are apart.
    pub fn overlap(&self, o: &Rect) -> f64 {
        let dx = self.hw + o.hw - (self.c.x - o.c.x).abs();
        let dy = self.hh + o.hh - (self.c.y - o.c.y).abs();
        dx.min(dy).max(0.0)
    }
    /// Distance from the center to the edge along unit vector `d`.
    pub fn reach(&self, d: P) -> f64 {
        let t = |h: f64, v: f64| if v.abs() < 1e-9 { f64::INFINITY } else { h / v.abs() };
        t(self.hw, d.x).min(t(self.hh, d.y))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cubic(pub P, pub P, pub P, pub P);

impl Cubic {
    pub fn line(a: P, b: P) -> Cubic {
        Cubic(a, a + (b - a) * (1.0 / 3.0), a + (b - a) * (2.0 / 3.0), b)
    }
    pub fn at(&self, t: f64) -> P {
        let u = 1.0 - t;
        self.0 * (u * u * u) + self.1 * (3.0 * u * u * t) + self.2 * (3.0 * u * t * t) + self.3 * (t * t * t)
    }
    pub fn rev(&self) -> Cubic {
        Cubic(self.3, self.2, self.1, self.0)
    }
    /// The part from `t` to the end (de Casteljau).
    pub fn after(&self, t: f64) -> Cubic {
        let mix = |a: P, b: P| a + (b - a) * t;
        let (ab, bc, cd) = (mix(self.0, self.1), mix(self.1, self.2), mix(self.2, self.3));
        let (abc, bcd) = (mix(ab, bc), mix(bc, cd));
        Cubic(mix(abc, bcd), bcd, cd, self.3)
    }
    pub fn samples(&self) -> impl Iterator<Item = P> + '_ {
        (0..=30).map(|i| self.at(i as f64 / 30.0))
    }
    /// Drop the leading part for which `inside` holds.
    fn leave(&self, inside: impl Fn(P) -> bool) -> Cubic {
        let Some(k) = (0..=100).find(|k| !inside(self.at(*k as f64 / 100.0))) else {
            return self.after(0.99);
        };
        if k == 0 {
            return *self;
        }
        let (mut lo, mut hi) = ((k - 1) as f64 / 100.0, k as f64 / 100.0);
        for _ in 0..30 {
            let mid = (lo + hi) / 2.0;
            if inside(self.at(mid)) {
                lo = mid
            } else {
                hi = mid
            }
        }
        self.after(hi)
    }
    pub fn leave_rect(&self, r: Rect) -> Cubic {
        self.leave(|q| r.contains(q))
    }
    pub fn leave_circle(&self, c: P, radius: f64) -> Cubic {
        self.leave(|q| (q - c).len() < radius)
    }
    /// Unit direction of travel at the end.
    pub fn end_dir(&self) -> P {
        (self.3 - self.at(0.97)).unit_or(p(0.0, 1.0))
    }
}
