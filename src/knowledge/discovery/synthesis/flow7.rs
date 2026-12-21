//! Fixed-grid, outward vector Taylor enclosure. No analytic trajectory callbacks.
use super::*;
use std::ops::{Add, Mul, Sub};
const Q: i128 = 1 << 36;
#[derive(Clone, Copy)]
struct I(i128, i128);
impl Add for I {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(self.0 + b.0, self.1 + b.1)
    }
}
impl Sub for I {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self(self.0 - b.1, self.1 - b.0)
    }
}
impl Mul for I {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        let p = [self.0 * b.0, self.0 * b.1, self.1 * b.0, self.1 * b.1];
        Self(
            p.iter().copied().min().unwrap().div_euclid(Q),
            -(-p.iter().copied().max().unwrap()).div_euclid(Q),
        )
    }
}
impl I {
    fn scale(self, n: i128) -> Self {
        Self(self.0.div_euclid(n), -(-self.1).div_euclid(n))
    }
    fn contains(self, v: Self) -> bool {
        self.0 <= v.0 && self.1 >= v.1
    }
}
fn field(cubic: bool, [x, y]: [I; 2], k: I) -> [I; 2] {
    if cubic {
        [y, I(0, 0) - k * x - (x * x * x + y).scale(4)]
    } else {
        let z = (x * y).scale(2);
        [k * x - z, z - y.scale(4)]
    }
}
fn step(cubic: bool, z: [I; 2], k: I, n: i128) -> Result<[I; 2]> {
    let tube = z.map(|x| x + I(-Q / 8, Q / 8));
    if !tube.iter().all(|&x| I(-2 * Q, 2 * Q).contains(x)) {
        return Err("domain");
    }
    let [x, y] = tube;
    let [a, b] = field(cubic, tube, k);
    let h = I(0, Q / n);
    if !x.contains(z[0] + h * a) || !y.contains(z[1] + h * b) {
        return Err("picard");
    }
    let acc = if cubic {
        [
            b,
            I(0, 0) - k * a - (I(3 * Q, 3 * Q) * x * x * a + b).scale(4),
        ]
    } else {
        let dz = (a * y + x * b).scale(2);
        [k * a - dz, dz - b.scale(4)]
    };
    let f = field(cubic, z, k);
    Ok(std::array::from_fn(|j| {
        z[j] + f[j].scale(n) + acc[j].scale(2 * n * n)
    }))
}
pub(super) fn run(raw: &[u8]) -> Result<()> {
    root(60000, |b, start, out| {
        let mut it = std::str::from_utf8(raw)
            .map_err(|_| "packet")?
            .split_whitespace();
        let mut get = || {
            it.next()
                .and_then(|v| v.parse::<i128>().ok())
                .filter(|v| (-1024..=1024).contains(v))
                .ok_or("coordinate")
        };
        let (mode, steps) = (get()?, get()?);
        let mut interval = || -> Result<I> {
            let (a, b) = (get()?, get()?);
            if a > b {
                return Err("interval");
            }
            Ok(I(a * (Q / 1024), b * (Q / 1024)))
        };
        let mut z = [interval()?, interval()?];
        let k = interval()?;
        if !matches!(mode, 0 | 1)
            || !matches!(steps, 4 | 16 | 64)
            || !I(Q / 4, 3 * Q / 4).contains(k)
            || it.next().is_some()
        {
            return Err("scope");
        }
        for _ in 0..steps {
            b.charge(0)?;
            z = step(mode == 1, z, k, steps * 4)?;
            for t in z {
                write!(out, " {} {}", t.0, t.1).map_err(|_| "row")?
            }
        }
        writeln!(out, " 60000 {} {}", rss()?, start.elapsed().as_nanos()).map_err(|_| "row")
    })
}
#[test]
fn signed() {
    assert_eq!((I(-1, 1) * I(1, 1)).0, -1);
    assert!(step(true, [I(2 * Q, 2 * Q); 2], I(Q, Q), 16).is_err());
}

/// G12 fixes the horizon and grid. Reuse the same validated Picard step.
pub(super) fn path16(
    m: i128,
    x: i128,
    y: i128,
    d: i128,
    k: i128,
    out: &mut Vec<u8>,
) -> Result<[i128; 4]> {
    if !(0..=1).contains(&m)
        || !(0..=4).contains(&d)
        || !(256..=768).contains(&k)
        || ![x, y].iter().all(|v| (120..=720).contains(v))
    {
        return Err("domain");
    }
    let grid = Q / 1024;
    let mut z = [x, y].map(|u| I((u - d) * grid, (u + d) * grid));
    for _ in 0..16 {
        z = step(m == 1, z, I(k * grid, k * grid), 64)?;
        for v in z {
            write!(out, " {} {}", v.0, v.1).map_err(|_| "step")?;
        }
    }
    Ok([z[0].0, z[0].1, z[1].0, z[1].1])
}
