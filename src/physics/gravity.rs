use crate::{
    kernel::{Law, Meter},
    math::V,
    *,
};
use std::time::Instant;
pub(crate) fn geometry(a: V, b: V, eps: f64) -> Result<(V, f64, f64)> {
    let d = b - a;
    let r2 = d.dot(d);
    Ok((d, r2, positive(r2 + eps * eps)?.sqrt()))
}
pub(crate) fn forces(x: &[V], m: &[f64], a: &mut [V], law: Law, meter: &mut Meter) -> Result<()> {
    let start = Instant::now();
    let result = (|| {
        meter.check()?;
        a.fill(V::default());
        for i in 0..x.len() {
            for j in i + 1..x.len() {
                meter.charge(false)?;
                let (d, _, s) = geometry(x[i], x[j], law.eps)?;
                let scale = positive(law.units.g() * m[i] * m[j] / positive(s * s * s)?)?;
                let f = d * scale;
                a[i] = (a[i] + f).check()?;
                a[j] = (a[j] - f).check()?;
            }
        }
        for (v, mass) in a.iter_mut().zip(m) {
            *v = (*v * (1. / mass)).check()?
        }
        meter.check()
    })();
    meter.force_time += start.elapsed();
    result
}
