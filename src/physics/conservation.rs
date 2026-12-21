use crate::{
    kernel::{Law, Meter, Units},
    math::V,
    matter::Store,
    physics::gravity::geometry,
    *,
};
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub mass: f64,
    pub p: V,
    pub angular: V,
    pub k: f64,
    pub u: f64,
    pub energy: f64,
    pub center: V,
    pub velocity: V,
    pub rg: f64,
    pub nearest: f64,
    pub min_nn: f64,
    pub max_nn: f64,
    pub low: V,
    pub high: V,
    units: Option<Units>,
    p_scale: f64,
    l_scale: f64,
}
impl Stats {
    pub fn drift(self, end: Self) -> Result<[f64; 3]> {
        if self.units.is_none() || self.units != end.units {
            return Err("unit mismatch");
        }
        let rel = |d: f64, scale: f64| finite(d / finite(scale)?.max(1e-15));
        Ok([
            rel((end.p - self.p).norm(), self.p_scale)?,
            rel((end.angular - self.angular).norm(), self.l_scale)?,
            rel(
                (end.energy - self.energy).abs(),
                self.energy.abs().max((self.k + self.u.abs()) * 1e-12),
            )?,
        ])
    }
}
pub(crate) fn measure(s: &Store, l: Law, nn: &mut [f64], b: &mut Meter) -> Result<Stats> {
    diagnostics(s, l, nn, b, true)
}
pub(crate) fn diagnostics(
    s: &Store,
    l: Law,
    nn: &mut [f64],
    b: &mut Meter,
    gravity: bool,
) -> Result<Stats> {
    b.check()?;
    let mut d = Stats {
        units: Some(l.units),
        ..Stats::default()
    };
    if s.count() == 0 {
        return Ok(d);
    }
    d.low = s.x[0];
    d.high = d.low;
    nn.fill(f64::INFINITY);
    for i in 0..s.count() {
        let o = s.get(i).ok_or("index")?;
        let x = o.x;
        let p = o.momentum()?;
        let a = x.cross(p);
        d.low = V(d.low.0.min(x.0), d.low.1.min(x.1), d.low.2.min(x.2));
        d.high = V(d.high.0.max(x.0), d.high.1.max(x.1), d.high.2.max(x.2));
        d.mass = positive(d.mass + o.m)?;
        d.p = (d.p + p).check()?;
        d.angular = (d.angular + a).check()?;
        d.center = (d.center + x * o.m).check()?;
        d.k = finite(d.k + o.kinetic()?)?;
        d.p_scale = finite(d.p_scale + p.norm())?;
        d.l_scale = finite(d.l_scale + a.norm())?;
        for j in i + 1..s.count() {
            b.charge(true)?;
            let (_, r2, r) = geometry(x, s.x[j], l.eps)?;
            nn[i] = nn[i].min(r2);
            nn[j] = nn[j].min(r2);
            if gravity {
                d.u = finite(d.u - positive(l.units.g() * o.m * s.m[j] / r)?)?;
            }
        }
    }
    d.energy = finite(d.k + d.u)?;
    d.center = (d.center * (1. / d.mass)).check()?;
    d.velocity = (d.p * (1. / d.mass)).check()?;
    if s.count() > 1 {
        d.min_nn = f64::INFINITY
    }
    for (i, r2) in nn.iter().enumerate() {
        let z = s.x[i] - d.center;
        d.rg = finite(d.rg + s.m[i] * z.dot(z))?;
        if s.count() > 1 {
            let r = r2.sqrt();
            d.nearest = finite(d.nearest + r)?;
            d.min_nn = d.min_nn.min(r);
            d.max_nn = d.max_nn.max(r)
        }
    }
    d.rg = finite(d.rg / d.mass)?.sqrt();
    d.nearest /= s.count() as f64;
    b.check()?;
    Ok(d)
}
