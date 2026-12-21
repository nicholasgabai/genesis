//! Stable minimized residuals. Packet order binds identity, domain and revision.
use super::*;
use std::{cmp::Reverse, collections::BinaryHeap};
const N: usize = 512;
const MAX: i64 = 200_000 * 200_000i64;
type Item = (i64, usize);
#[derive(Default, Clone, Copy)]
struct BoxScore {
    stage: usize,
    lo: i64,
}
pub(super) fn nested<T: Ord>(old: (T, T), new: (T, T)) -> Result<()> {
    if old.0 <= new.0 && new.0 <= new.1 && new.1 <= old.1 {
        Ok(())
    } else {
        Err("containment")
    }
}

fn term(id: usize, x: i64, y: i64) -> i64 {
    let a = (id % 16) as i64 - 8;
    let b = (id / 16) as i64 - 16;
    (y - x * (a + b * x)).pow(2)
}
pub(super) fn run(raw: &[u8]) -> Result<()> {
    study(raw, false)
}
pub(super) fn study(raw: &[u8], extended: bool) -> Result<()> {
    profile(raw, extended, false)
}
pub(super) fn profile(raw: &[u8], extended: bool, timed: bool) -> Result<()> {
    root(980000, |budget, start, out| {
        let mut it = std::str::from_utf8(raw)
            .map_err(|_| "input")?
            .split_whitespace();
        let mut get = || {
            it.next()
                .and_then(|s| s.parse::<usize>().ok())
                .ok_or("field")
        };
        let (n, k, m, method, layout, cap) = (get()?, get()?, get()?, get()?, get()?, get()?);
        if !(1..=N).contains(&n)
            || !(1..=n).contains(&k)
            || !matches!(m, 8 | 64)
            || method > if extended { 9 } else { 6 }
            || (extended
                && (!matches!(method, 1 | 2 | 3 | 5 | 7 | 8 | 9)
                    || n != 128
                    || cap != 2048
                    || layout == 1))
            || layout > 2
            || cap > 2048
        {
            return Err("scope");
        }
        let mut data = [(0, 0); 68];
        for p in &mut data[..m + 4] {
            let mut val = || {
                it.next()
                    .and_then(|s| s.parse::<i64>().ok())
                    .filter(|x| x.abs_diff(0) <= 100000)
                    .ok_or("sample")
            };
            *p = (val()?, val()?);
            if p.0.abs() > 64 {
                return Err("x");
            }
        }
        if it.next().is_some() {
            return Err("extra");
        }
        let model = |i: usize| match layout {
            1 => n - 1 - i,
            2 => i % 8,
            _ => i,
        };
        let cuts = [0, 1, m / 4, m / 2, m];
        let mut boxes = [BoxScore::default(); N];
        let mut offers = BinaryHeap::<Item>::with_capacity(k + 1);
        let mut queue = BinaryHeap::with_capacity(n);
        let mut list = Vec::with_capacity(n);
        let (mut calls, mut terms, mut ops) = (0, 0, 0);
        let mut update = |i: usize, s: usize, b: &mut BoxScore| -> Result<bool> {
            if calls >= cap {
                return Ok(false);
            }
            let upper = |a: BoxScore| a.lo + (m - cuts[a.stage]) as i64 * MAX;
            let old = (b.lo, upper(*b));
            for &(x, y) in &data[cuts[b.stage]..cuts[s]] {
                b.lo += term(model(i), x, y);
                terms += 1
            }
            calls += 1;
            b.stage = s;
            nested(old, (b.lo, upper(*b)))?;
            Ok(true)
        };
        let mut stopped = false;
        let queued = (2..=4).contains(&method);
        let mut setup = 0;
        if queued {
            for (i, b) in boxes[..n].iter_mut().enumerate() {
                if !update(i, 1, b)? {
                    stopped = true;
                    break;
                }
                if method == 4 {
                    list.push((b.lo, i))
                } else {
                    queue.push(Reverse((b.lo, i)));
                    ops += 1
                }
            }
            if method == 4 {
                list.sort_unstable_by(|a, b| b.cmp(a))
            }
            setup = start.elapsed().as_nanos();
        }
        let threshold = |h: &BinaryHeap<Item>| {
            if h.len() == k {
                h.peek().unwrap().0
            } else {
                i64::MAX
            }
        };
        let mut skipped = 0;
        let mut bounds = 0;
        let mut cursor = 0;
        for j in 0..4 * n {
            if stopped || (method == 6 && k == n) {
                break;
            }
            budget.charge(0)?;
            let (lo, i) = if method == 4 {
                let Some(t) = list.pop() else { break };
                t
            } else if queued {
                let Some(Reverse(t)) = queue.pop() else { break };
                ops += 1;
                t
            } else if j < n {
                (0, j)
            } else {
                break;
            };
            if queued && lo > threshold(&offers) {
                break;
            }
            // A sibling group spans consecutive slopes at a fixed quadratic coefficient.
            // The prediction interval is the hull of its two endpoints, also for negative x.
            if method == 9 {
                if i < cursor {
                    continue;
                }
                if i % 8 == 0 && offers.len() == k {
                    let mut lower = 0;
                    for &(x, y) in &data[..4] {
                        let predict = |j| {
                            let a = model(j);
                            x * ((a % 16) as i64 - 8 + x * ((a / 16) as i64 - 16))
                        };
                        let (a, c) = (predict(i), predict(i + 7));
                        lower += (y - y.clamp(a.min(c), a.max(c))).pow(2);
                    }
                    bounds += 1;
                    if lower > threshold(&offers) {
                        cursor = i + 8;
                        skipped += 8;
                        continue;
                    }
                }
            }
            if method == 8 && model(i) < i {
                boxes[i] = boxes[model(i)];
                list.push((boxes[i].lo, i));
                continue;
            }
            let b = &mut boxes[i];
            for _ in 0..4 {
                let stage = if method <= 2 || matches!(method, 7 | 8) {
                    4
                } else {
                    b.stage + 1
                };
                if !update(i, stage, b)? {
                    stopped = true;
                    break;
                }
                if b.stage == 4 {
                    if matches!(method, 1 | 7 | 8) {
                        list.push((b.lo, i))
                    } else {
                        offers.push((b.lo, i));
                        ops += 1;
                        if offers.len() > k {
                            offers.pop();
                            ops += 1
                        }
                    }
                    break;
                }
                if b.lo > threshold(&offers) {
                    break;
                }
                if method == 3 {
                    queue.push(Reverse((b.lo, i)));
                    ops += 1;
                    break;
                }
            }
        }
        let candidate = start.elapsed().as_nanos();
        if matches!(method, 7 | 8) {
            list.sort_unstable();
            list.truncate(k);
        } else if method != 1 {
            list = offers.into_vec()
        } else if list.len() > k {
            list.select_nth_unstable(k);
            list.truncate(k)
        }
        if !matches!(method, 7 | 8) {
            list.sort_unstable();
        }
        let selected = start.elapsed().as_nanos();
        let mut held = 0;
        if !stopped && method != 6 {
            if list.len() != k {
                return Err("incomplete");
            }
            for &(x, y) in &data[m..m + 4] {
                held += term(model(list[0].1), x, y)
            }
        }
        let mut elapsed = start.elapsed().as_nanos();
        write!(
            out,
            "{} {calls} {terms} {ops} {held} ",
            usize::from(stopped)
        )
        .map_err(|_| "row")?;
        for b in &boxes[..n] {
            write!(out, "{}", b.stage).map_err(|_| "row")?
        }
        if method == 6 && k == n {
            for i in 0..n {
                write!(out, " {i}").map_err(|_| "row")?
            }
        } else {
            for (v, i) in &list {
                write!(out, " {i}").map_err(|_| "row")?;
                if method != 6 {
                    write!(out, " {v}").map_err(|_| "row")?
                }
            }
        }
        if extended {
            let mut ties = 0u128;
            for (i, b) in boxes[..n].iter().enumerate() {
                if b.stage == 4 && b.lo == list[0].0 {
                    ties |= 1u128 << i;
                }
            }
            elapsed = start.elapsed().as_nanos();
            write!(out, " {ties} {bounds} {skipped}").map_err(|_| "row")?;
        }
        if timed {
            write!(out, " {candidate} {selected}").map_err(|_| "timing")?;
        }
        writeln!(out, " 980000 {setup} {} {elapsed}", rss()?).map_err(|_| "row")
    })
}
#[test]
fn intersection() {
    assert!(nested((0, 1), (1, 1)).is_ok());
    assert!(nested((0, 1), (2, 3)).is_err());
    assert!(nested((0, 1), (1, 0)).is_err());
}
