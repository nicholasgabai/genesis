//! Finite synthetic birth, evaluated privately before a family receipt commits.
use super::super::Streams;
use crate::Result;

type Candidate = ([[f64; 5]; 4], usize, [u64; 2]);
pub(crate) fn transform(raw: &[u8]) -> Result<Candidate> {
    let mut a = std::str::from_utf8(raw)
        .map_err(|_| "packet")?
        .split_whitespace();
    let mut get = || a.next().and_then(|x| x.parse::<u64>().ok()).ok_or("header");
    if get()? != 15 {
        return Err("version");
    }
    let (seed, serial, stochastic, membership) = (get()?, get()?, get()?, get()?);
    if seed >= 1 << 32
        || serial == 0
        || serial >= 1 << 24
        || stochastic > 1
        || !matches!(membership, 3 | 12 | 15)
    {
        return Err("authorization");
    }
    let mut rng = Streams::new(seed | (serial << 32), "base");
    let draws = [rng.draw(1), rng.draw(4)];
    let scale = 1. + stochastic as f64 * ((draws[0] % 41) as f64 - 20.) / 1000.;
    let mut out = [[0.; 5]; 4];
    let mut cm = [0.; 5];
    let n = membership.count_ones() as usize;
    for (i, row) in out[..n].iter_mut().enumerate() {
        let slot = a
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or("identity")?;
        if slot != i + membership.trailing_zeros() as usize {
            return Err("duplicate or wrong member");
        }
        for v in row.iter_mut() {
            *v = crate::finite(a.next().and_then(|s| s.parse().ok()).ok_or("quantity")?)?;
        }
        if !(1e6..=2e10).contains(&row[0])
            || row[1..3].iter().any(|x| x.abs() > 20.)
            || row[3..].iter().any(|x| x.abs() > 1.)
        {
            return Err("domain");
        }
        cm[0] += row[0];
        for j in 1..5 {
            cm[j] += row[0] * row[j]
        }
    }
    if a.next().is_some() {
        return Err("surplus");
    }
    for pair in out[..n].as_chunks::<2>().0 {
        let d = (pair[0][1] - pair[1][1]).hypot(pair[0][2] - pair[1][2]);
        if !(4.0..=12.).contains(&d) || !(4.0..=12.).contains(&(d * scale)) {
            return Err("unresolved radius");
        }
    }
    if stochastic != 0 {
        for row in &mut out[..n] {
            for j in 1..5 {
                let center = cm[j] / cm[0];
                row[j] = center + (row[j] - center) * if j < 3 { scale } else { 1. / scale };
                if row[j].abs() > if j < 3 { 20. } else { 1. } {
                    return Err("outside solver");
                }
            }
        }
    }
    for (i, r) in out[..n].iter().enumerate() {
        if out[..i]
            .iter()
            .any(|t| (t[1] - r[1]).hypot(t[2] - r[2]) < 1.)
        {
            return Err("close");
        }
    }
    Ok((out, n, draws))
}
#[cfg(test)]
#[test]
fn exclusive() {
    assert!(transform(b"15 1 1 1 3 0 2000000 1 2 0 0 1 2000000 9 2 0 0").is_ok());
    assert!(transform(b"15 1 1 1 3 0 2000000 1 2 0 0 0 2000000 9 2 0 0").is_err());
    assert!(transform(b"15 1 1 1 7").is_err());
}
