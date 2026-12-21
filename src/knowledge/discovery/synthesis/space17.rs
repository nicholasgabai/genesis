//! A bounded SI bridge to the existing octree and Verlet scratch state.
use super::*;
use crate::{
    kernel::{Law, Meter, WALL},
    math::V,
    matter::{Object, Store, Table},
    physics::Scratch,
};

fn parse(raw: &[u8]) -> Result<(Store, Law, u8)> {
    let mut tokens = std::str::from_utf8(raw)
        .map_err(|_| "text")?
        .split_whitespace();
    let mut num = || {
        tokens
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or("integer")
    };
    let (n, mode, ticks) = (num()?, num()?, num()?);
    if !(2..=256).contains(&n) || mode > 3 || ![8, 16, 32, 64, 128].contains(&ticks) {
        return Err("scope");
    }
    let mut val = || crate::finite(tokens.next().and_then(|s| s.parse().ok()).ok_or("number")?);
    let result = load(n, mode as u8, ticks, &mut val)?;
    if tokens.next().is_some() {
        return Err("extra");
    }
    Ok(result)
}
pub(super) fn load(
    n: usize,
    mode: u8,
    ticks: usize,
    val: &mut impl FnMut() -> Result<f64>,
) -> Result<(Store, Law, u8)> {
    let units = Units::Si;
    let mut table = Table::new()?;
    let mix = table.intern(&[(1, 1.)])?;
    let mut s = Store::new(n, units, table)?;
    for i in 0..n {
        let (m, x, y, v, w) = (val()?, val()?, val()?, val()?, val()?);
        if !(1e3..=2e10).contains(&m) || x.abs().max(y.abs()) > 256. || v.abs().max(w.abs()) > 4. {
            return Err("domain");
        }
        s.insert(Object {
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

    Ok((
        s,
        Law {
            units,
            eps: 0.25,
            dt: 1. / ticks as f64,
        },
        mode,
    ))
}
fn phase(out: &mut Vec<u8>, scratch: &Scratch, trace: u64) -> Result<()> {
    if let Some(t) = &scratch.tree {
        t.evidence(trace, out)?;
    }
    for a in &scratch.a {
        write!(out, " {:e} {:e}", a.0, a.1).map_err(|_| "trace")?;
    }
    Ok(())
}
pub(super) fn run(raw: &[u8]) -> Result<()> {
    root(500000, |lease, start, out| {
        advance(parse(raw)?, lease, start, out)
    })
}
pub(super) fn advance(
    (mut s, law, mode): (Store, Law, u8),
    lease: &mut Budget,
    start: Instant,
    out: &mut Vec<u8>,
) -> Result<()> {
    let n = s.count();
    let mut m = Meter::new(WALL.saturating_sub(start.elapsed()));
    let mut a = Scratch::new(n, (mode != 0).then_some(0.8))?;
    let mut req = crate::physics::tree::Resolution {
        profile: mode,
        trace: 0,
    };
    let t = Instant::now();
    a.initial_with(&s, law, &mut m, &mut req)?;
    let init = t.elapsed();
    phase(out, &a, req.trace)?;
    let t = Instant::now();
    a.advance_with(&mut s, law, &mut m, &mut req)?;
    let elapsed = init + t.elapsed();
    phase(out, &a, req.trace)?;
    for (p, v) in s.x.iter().zip(&s.v) {
        write!(out, " {:e} {:e} {:e} {:e}", p.0, p.1, v.0, v.1).map_err(|_| "trace")?;
    }
    if m.force + m.aggregate + m.visits > 250000 {
        return Err("budget: walk");
    }
    lease.charge(0)?;
    writeln!(
        out,
        " {} {} {} {} 500000 {} {} {} {} {}",
        m.force,
        m.aggregate,
        m.visits,
        a.bytes(),
        m.build_time.as_nanos(),
        m.force_time.as_nanos(),
        elapsed.as_nanos(),
        rss()?,
        start.elapsed().as_nanos()
    )
    .map_err(|_| "trace")
}
#[test]
fn bounded_packet() {
    assert!(parse(b"2 3 8 1000 0 0 0 0 1000 0 0 0 0").is_ok());
    assert!(parse(b"2 3 8 1000 NaN 0 0 0 1000 0 0 0 0").is_err());
    assert!(parse(b"257 3 8").is_err());
}
