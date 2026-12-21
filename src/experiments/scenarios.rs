use crate::{kernel::*, math::V, matter::*, *};
use std::time::Duration;
struct Random(u64);
impl Random {
    fn draw(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn cube(&mut self) -> V {
        let mut f = || 2. * self.draw() - 1.;
        V(f(), f(), f())
    }
    fn bell(&mut self) -> V {
        let mut f = || (0..12).map(|_| self.draw()).sum::<f64>() - 6.;
        V(f(), f(), f())
    }
}
pub fn create(
    name: &str,
    n: usize,
    seed: u64,
    steps: usize,
    l: Law,
    wall: Duration,
) -> Result<Universe> {
    configured(
        name,
        n,
        seed,
        Run {
            steps,
            samples: 2,
            theta: None,
        },
        l,
        wall,
    )
}
pub fn configured(
    name: &str,
    n: usize,
    seed: u64,
    run: Run,
    l: Law,
    wall: Duration,
) -> Result<Universe> {
    let b = Meter::new(wall);
    run.preflight(n)?;
    l.validate()?;
    match name {
        "two-body" if n != 2 => return Err("two-body requires 2 objects"),
        "symmetric" if n != 3 => return Err("symmetric requires 3 objects"),
        "clustered" if n < 2 => return Err("clustered requires at least 2 objects"),
        "two-body" | "symmetric" | "clustered" | "uniform" | "cold" | "paired" | "gaussian" => (),
        _ => return Err("unknown scenario"),
    }
    let mut table = Table::new()?;
    let mix = table.intern(&[(1, 1.)])?;
    let mut s = Store::new(n, l.units, table)?;
    let mut rng = Random(seed);
    let mut velocities = Random(seed ^ 0x123456789abcdef);
    for i in 0..n {
        if i % 64 == 0 {
            b.check()?
        }
        let sign = if i % 2 == 0 { -1. } else { 1. };
        let mut m = 1. / n as f64;
        let mut v = V::default();
        let x = match name {
            "two-body" => {
                m = 1.;
                let r = positive(1. + l.eps * l.eps)?.sqrt();
                v.1 = sign * positive(2. * l.units.g() / positive(r * r * r)?)?.sqrt() * 0.5;
                V(sign * 0.5, 0., 0.)
            }
            "symmetric" => V(i as f64 - 1., 0., 0.),
            "clustered" => rng.bell() * 0.1 + V(sign * 0.6, 0., 0.),
            "gaussian" => rng.bell() * 0.4,
            _ => rng.cube(),
        };
        if matches!(name, "uniform" | "gaussian" | "clustered") {
            v = rng.cube() * 0.05
        }
        if name == "paired" {
            v = velocities.cube() * 0.05
        }
        s.insert(Object {
            units: l.units,
            id: i as u64,
            x,
            v,
            m,
            radius: 0.001,
            mix,
            birth: 0.,
            flags: 0,
        })?;
    }
    Universe::configured(s, l, run, b)
}
