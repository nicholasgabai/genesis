//! P14. A private complete-step transaction over the existing SI universe.
use super::*;
use crate::{
    chemistry::{Batch, MolPerL, PerSecond, Seconds},
    kernel::{Law, Meter, Universe, WALL},
    math::V,
    matter::{Object, Store, Table},
    physics::tree::Tree,
};
const TARIFF: usize = 100_000;
struct Cell {
    xy: [MolPerL; 2],
    joules: f64,
    gain: f64,
    lamp: f64,
}
fn number(args: &mut std::str::SplitWhitespace<'_>) -> Result<f64> {
    let v = args
        .next()
        .and_then(|x| x.parse::<f64>().ok())
        .ok_or("number")?;
    crate::finite(v)
}
fn radius(u: &Universe) -> Result<f64> {
    let get = |i| u.state().get(i).map(|o| o.x).ok_or("body");
    let r = (get(0)? - get(1)?).norm();
    if !(4.0..=12.).contains(&r) {
        return Err("outside local domain");
    }
    Ok(r)
}
fn guard(u: &Universe) -> Result<()> {
    for i in 0..u.state().count() {
        for j in 0..i {
            let x = |i| u.state().get(i).map(|o| o.x).ok_or("slot");
            if (x(i)? - x(j)?).norm() < 1. {
                return Err("unresolved close approach");
            }
        }
    }
    Ok(())
}
pub(super) fn run(raw: &[u8]) -> Result<()> {
    profile(raw, false)
}
pub(super) fn profile(raw: &[u8], timed: bool) -> Result<()> {
    root(TARIFF, |lease, start, out| {
        let mut a = std::str::from_utf8(raw)
            .map_err(|_| "text")?
            .split_whitespace();
        if a.next() != Some("P14.1") {
            return Err("revision");
        }
        let mut int = || {
            a.next()
                .and_then(|x| x.parse::<usize>().ok())
                .ok_or("integer")
        };
        let (n, ticks, sub, split, index, coupled) =
            (int()?, int()?, int()?, int()?, int()?, int()?);
        if !matches!(n, 1 | 2 | 4 | 8 | 16)
            || !matches!(ticks, 16 | 32 | 64)
            || !matches!(sub, 16 | 64 | 256)
            || split > 1
            || index > 1
            || coupled > 1
            || coupled == 1 && n < 2
        {
            return Err("scope");
        }
        let dt = 8. / ticks as f64;
        let units = Units::Si;
        let mut table = Table::new()?;
        let mix = table.intern(&[(1, 1.)])?;
        let mut store = Store::new(n, units, table)?;
        for i in 0..n {
            let mut get = || number(&mut a);
            let (m, x, y, v, w) = (get()?, get()?, get()?, get()?, get()?);
            if !(1e6..=2e10).contains(&m)
                || x.abs() > 20.
                || y.abs() > 20.
                || v.abs() > 1.
                || w.abs() > 1.
            {
                return Err("body domain");
            }
            store.insert(Object {
                units,
                id: i as u64,
                x: V(x, y, 0.),
                v: V(v, w, 0.),
                m,
                radius: 0.01,
                mix,
                birth: 0.,
                flags: 0,
            })?;
        }
        let cell = if coupled == 1 {
            let mut get = || number(&mut a);
            let (gain, lamp, x, y, joules) = (get()?, get()?, get()?, get()?, get()?);
            if !(1.0..=5.).contains(&gain)
                || gain.fract() != 0.
                || !(0.0..=1.25).contains(&lamp)
                || (x + y - 1.).abs() > 2e-12
                || !(0.0..=40.).contains(&joules)
            {
                return Err("cell domain");
            }
            Some(Cell {
                xy: [MolPerL(x), MolPerL(y)],
                joules,
                gain,
                lamp,
            })
        } else {
            None
        };
        if a.next().is_some() {
            return Err("extra");
        }
        let remaining = || WALL.saturating_sub(start.elapsed());
        let mut u = Universe::new(
            store,
            Law {
                units,
                eps: 0.25,
                dt,
            },
            1,
            Meter::new(remaining()),
        )?;
        guard(&u)?;
        let r0 = if cell.is_some() { radius(&u)? } else { 1. };
        let t = Instant::now();
        u.step()?;
        let step = t.elapsed().as_nanos();
        guard(&u)?;
        let s = u.stats()?;
        let t = Instant::now();
        let mut mask = 0u32;
        let mut visit = |i: usize| -> Result<()> {
            let p = u.state().get(i).ok_or("slot")?;
            let q = u.state().get(1).unwrap_or(p);
            if (p.x - q.x).norm() <= 12. {
                mask |= 1 << i
            }
            Ok(())
        };
        if index == 1 {
            for &i in Tree::new(n, 0.)?.locality(u.state(), u.meter())? {
                visit(i)?
            }
        } else {
            for i in 0..n {
                visit(i)?
            }
        }
        let spatial = t.elapsed().as_nanos();
        write!(out, "P14.1 {mask}").map_err(|_| "trace")?;
        for i in 0..n {
            let p = u.state().get(i).ok_or("slot")?;
            write!(
                out,
                " {} {} {} {} {} {}",
                p.id, p.m, p.x.0, p.x.1, p.v.0, p.v.1
            )
            .map_err(|_| "trace")?;
        }
        write!(
            out,
            " {} {} {} {} {} {}",
            s.mass, s.p.0, s.p.1, s.angular.2, s.k, s.u
        )
        .map_err(|_| "trace")?;
        let mut work = 0;
        let mut timing = 0;
        if let Some(c) = cell {
            let exposure = |r: f64| c.lamp * 64. / (r * r);
            let q = if split == 0 {
                exposure(r0)
            } else {
                (exposure(r0) + exposure(radius(&u)?)) * 0.5
            };
            let j = c.joules + q * dt;
            let k = PerSecond(0.125 + c.gain * q / 64.);
            let mut batch = Batch::pair(c.xy, [k, k], sub);
            batch.duration = Seconds(dt);
            // The prepaid tariff includes a reserved 280-unit chemistry slice.
            let a = Instant::now();
            let (v, _) = batch.evolve(&mut Budget::new(280, remaining()))?;
            timing = a.elapsed().as_nanos();
            work = v.work;
            let [x, y] = v.state;
            if (x.0 + y.0 - 1.).abs() > 2e-12 || j > 40. {
                return Err("ledger");
            }
            write!(
                out,
                " {q} {} {} {j} {} {}",
                x.0,
                y.0,
                298.15 + j / 4.,
                v.error
            )
            .map_err(|_| "trace")?;
        }
        lease.charge(0)?;
        if timed {
            write!(out, " {timing}").map_err(|_| "trace")?;
        }
        writeln!(
            out,
            " R {} {} {work} {step} {spatial} {TARIFF} {} {}",
            u.meter().force,
            u.meter().diagnostic,
            rss()?,
            start.elapsed().as_nanos()
        )
        .map_err(|_| "trace")
    })
}
#[cfg(test)]
#[test]
fn outside() {
    assert!(run(b"P14.0").is_err());
    assert!(run(b"P14.1 2 32 64 1 0 0 2000000 0 0 0 0 2000000 0 0 0 0").is_err());
    assert!(run(b"P14.1 16 128 64 1 0 1").is_err());
}
