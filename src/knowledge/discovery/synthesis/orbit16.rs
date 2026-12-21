//! First kick/drift inverse objective. No central mass or acceleration supplied.
use super::*;

pub(super) fn receive(raw: &[u8]) -> Result<[f64; 15]> {
    let mut a = std::str::from_utf8(raw)
        .map_err(|_| "packet")?
        .split_whitespace();
    let mut data = [0.; 15];
    for x in &mut data {
        *x = crate::finite(a.next().and_then(|v| v.parse().ok()).ok_or("number")?)?;
    }
    if a.next().is_some() {
        return Err("privileged or surplus input");
    }
    Ok(data)
}
pub(super) fn run(raw: &[u8]) -> Result<()> {
    root(10000, |lease, start, out| {
        score(receive(raw)?, lease, start, out)
    })
}
pub(super) fn score(
    z: [f64; 15],
    lease: &mut Budget,
    start: Instant,
    out: &mut Vec<u8>,
) -> Result<()> {
    for (i, x) in z.iter().enumerate() {
        if x.abs() > 20. || (8..11).contains(&i) && *x <= 0. {
            return Err("domain");
        }
    }
    let mut mask = 0u8;
    let mut best = u128::MAX;
    for i in 0..6 {
        let mut acc = [0.; 2];
        for j in [0, 2, 3] {
            let x = z[2 * j] - z[2];
            let y = z[2 * j + 1] - z[3];
            let r = x * x + y * y;
            if r < 1. {
                return Err("close");
            }
            let a = r + if i < 3 { 0.0625 } else { 0. };
            let mu = if j == 0 {
                [0.9, 1., 1.1][i % 3]
            } else {
                z[7 + j]
            };
            acc[0] += mu * x / (a * a.sqrt());
            acc[1] += mu * y / (a * a.sqrt());
        }
        let mut loss = 0u128;
        for j in 0..2 {
            let p = z[j + 2] + z[j + 11] / 8. + acc[j] / 128.;
            let e =
                ((p * 1e9).round_ties_even() - (z[13 + j] * 1e9).round_ties_even()).abs() as u128;
            loss = loss
                .checked_add(e.checked_mul(e).ok_or("square")?)
                .ok_or("loss")?;
        }
        if loss < best {
            mask = 0;
            best = loss
        }
        if loss == best {
            mask |= 1 << i
        }
        write!(out, "{loss} ").map_err(|_| "record")?;
    }
    lease.charge(0)?;
    writeln!(
        out,
        "{mask} 10000 {} {}",
        rss()?,
        start.elapsed().as_nanos()
    )
    .map_err(|_| "record")
}
#[cfg(test)]
#[test]
fn isolation() {
    assert!(receive(b"1 2").is_err());
    assert!(receive(b"0 0 8 0 1 0 0 1 .001 1 .001 0 0 8 0 1").is_err());
    assert!(run(b"0 0 0 0 1 0 0 1 .001 1 .001 0 0 8 0").is_err());
}
