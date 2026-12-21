//! Native trajectory objective of the existing encounter dispatcher.
use super::super::{dag::journal, flow7, select8};
use super::*;
use std::{cmp::Reverse, collections::BinaryHeap, fmt::Write as _};
const TAG: &str = "F12.1/flow7-Q36-PicardTaylor2-16-quarter-xy/normalized/SSE-all/V1";
type Rect = [i128; 4];
#[derive(Clone, Copy, PartialEq, Eq)]
struct Domain {
    field: i128,
    x: i128,
    y: i128,
    d: i128,
    k: i128,
}
impl Domain {
    fn covers(self, q: Self) -> bool {
        self.field == q.field
            && self.k == q.k
            && (self.x - q.x).abs().max((self.y - q.y).abs()) + q.d <= self.d
    }
    fn valid(self) -> bool {
        (0..=1).contains(&self.field)
            && (0..=4).contains(&self.d)
            && (120..=720).contains(&self.x)
            && (120..=720).contains(&self.y)
            && (320..=656).contains(&self.k)
            && (self.k - 320) % 48 == 0
    }
}
#[derive(Clone, Copy)]
struct Record {
    key: Domain,
    rect: Rect,
}
fn number(it: &mut std::str::SplitWhitespace<'_>) -> Result<i128> {
    it.next()
        .and_then(|s| s.parse().ok())
        .filter(|v| (-1_000_000_000_000i128..=1_000_000_000_000).contains(v))
        .ok_or("number")
}
fn decode(body: &str, cap: usize) -> Result<Vec<Record>> {
    let mut rows = Vec::<Record>::with_capacity(cap);
    if !body.is_empty() {
        let mut lines = body.split(';');
        if lines.next() != Some(TAG) {
            return Err("revision");
        }
        for line in lines {
            let mut words = line.split_whitespace();
            let mut get = || number(&mut words);
            let key = Domain {
                field: get()?,
                x: get()?,
                y: get()?,
                d: get()?,
                k: get()?,
            };
            let rect = [get()?, get()?, get()?, get()?];
            if rows.len() >= cap
                || !key.valid()
                || words.next().is_some()
                || rect[0] > rect[1]
                || rect[2] > rect[3]
                || rows.iter().any(|r| r.key == key)
            {
                return Err("certificate");
            }
            rows.push(Record { key, rect })
        }
    }
    Ok(rows)
}
fn encode(rows: &[Record]) -> Result<String> {
    let mut body = String::with_capacity(4096);
    if !rows.is_empty() {
        body.push_str(TAG)
    }
    for Record {
        key: Domain { field, x, y, d, k },
        rect: [a, b, c, d1],
    } in rows
    {
        write!(body, ";{field} {x} {y} {d} {k} {a} {b} {c} {d1}").map_err(|_| "body")?;
    }
    if body.len() > 3500 {
        return Err("capacity");
    }
    Ok(body)
}
fn distance(rect: Rect, [x, y]: [i128; 2]) -> i128 {
    (x - x.clamp(rect[0], rect[1])).pow(2) + (y - y.clamp(rect[2], rect[3])).pow(2)
}
#[derive(Default)]
struct Metrics {
    look: u128,
    solve: u128,
    planning: u128,
    hits: usize,
    wide: usize,
    calls: usize,
    evicted: usize,
}
struct Request {
    mode: i128,
    cap: usize,
    domains: [Domain; 4],
    target: [[i128; 2]; 4],
    limit: usize,
}
impl Request {
    fn search(
        &self,
        pin: &str,
        b: &mut Budget,
        out: &mut Vec<u8>,
        t: &mut Metrics,
    ) -> Result<String> {
        let now = Instant::now();
        let old = decode(pin, self.cap)?;
        let mut next = old.clone();
        next.reserve_exact(self.cap - old.len());
        let mut exact = [[None; 4]; 8];
        let mut lower = [[0i128; 4]; 8];
        let mut queue = BinaryHeap::with_capacity(8);
        for i in 0..8 {
            for j in 0..4 {
                let key = Domain {
                    k: 320 + 48 * i as i128,
                    ..self.domains[j]
                };
                if self.mode < 2 {
                    continue;
                }
                let start = Instant::now();
                for (idx, r) in old.iter().enumerate() {
                    if r.key == key {
                        exact[i][j] = Some(r.rect);
                        lower[i][j] = distance(r.rect, self.target[j]);
                        write!(out, " E {i} {j} {idx}").map_err(|_| "trace")?;
                        break;
                    }
                    if (self.mode == 3 || (self.mode == 4 && key.d == 0 && r.key.d > 0))
                        && r.key.covers(key)
                    {
                        lower[i][j] = lower[i][j].max(distance(r.rect, self.target[j]));
                        t.wide += 1;
                        write!(out, " B {i} {j} {idx}").map_err(|_| "trace")?;
                    }
                }
                t.look += start.elapsed().as_nanos();
            }
            queue.push(Reverse((lower[i].iter().sum::<i128>(), i, 0usize)));
        }
        let mut best = i128::MAX;
        let mut winners = 0u16;
        for _ in 0..32 {
            let Some(Reverse((bound, i, j))) = queue.pop() else {
                break;
            };
            b.charge(0)?;
            if self.mode != 0 && Rule::Top.holds(bound, best) {
                break;
            }
            let rect = if let Some(v) = exact[i][j] {
                t.hits += 1;
                v
            } else {
                if t.calls >= self.limit {
                    return Err("budget: integrations");
                }
                let key = Domain {
                    k: 320 + 48 * i as i128,
                    ..self.domains[j]
                };
                write!(out, " T {i} {j}").map_err(|_| "trace")?;
                let start = Instant::now();
                let v = flow7::path16(key.field, key.x, key.y, key.d, key.k, out)?;
                t.solve += start.elapsed().as_nanos();
                t.calls += 1;
                // Point results with no reusable parent are poor persistence bets.
                let retain = self.mode != 4 || key.d > 0 || old.iter().any(|r| r.key.covers(key));
                if self.mode >= 2 && retain && !next.iter().any(|r| r.key == key) {
                    if next.len() == self.cap {
                        next.remove(0);
                        t.evicted += 1
                    }
                    next.push(Record { key, rect: v })
                }
                v
            };
            let term = distance(rect, self.target[j]);
            select8::nested((lower[i][j], i128::MAX), (term, term))?;
            let score = bound - lower[i][j] + term;
            write!(out, " S {i} {j} {score}").map_err(|_| "trace")?;
            if j < 3 {
                queue.push(Reverse((score, i, j + 1)))
            } else if score <= best {
                if score < best {
                    winners = 0;
                    best = score
                }
                winners |= 1 << i;
            }
        }
        if winners == 0 {
            return Err("unresolved");
        }
        write!(out, " W {winners} {best}").map_err(|_| "trace")?;
        let next = encode(&next)?;
        t.planning = now.elapsed().as_nanos();
        Ok(next)
    }
}
pub(super) fn run(raw: &str, b: &mut Budget, start: Instant, out: &mut Vec<u8>) -> Result<()> {
    let (spec, pin) = raw.split_once('\n').ok_or("grant")?;
    let mut it = spec.split_whitespace();
    let name = it.next().ok_or("name")?;
    let action = it.next().ok_or("action")?;
    if matches!(action, "batch" | "interrupt" | "renamed") && it.clone().next().is_none() {
        return publish(name, action, pin, b, start, out);
    }
    let (pin, history) = if action == "admit" {
        pin.split_once('\n').ok_or("history")?
    } else {
        (pin, "")
    };
    if !matches!(action, "save" | "interrupt" | "renamed" | "ram" | "admit") {
        return Err("action");
    }
    let mut get = || number(&mut it);
    let (mode, cap, field, limit) = (get()?, get()?, get()?, get()?);
    if !(0..=4).contains(&mode)
        || !matches!(cap, 16 | 32)
        || !(0..=32).contains(&limit)
        || pin.len() > 3500
    {
        return Err("scope");
    }
    let mut req = Request {
        mode,
        cap: cap as usize,
        domains: [Domain {
            field,
            x: 0,
            y: 0,
            d: 0,
            k: 320,
        }; 4],
        target: [[0; 2]; 4],
        limit: limit as usize,
    };
    for j in 0..4 {
        let key = &mut req.domains[j];
        key.x = get()?;
        key.y = get()?;
        key.d = get()?;
        if !key.valid() {
            return Err("domain");
        }
        req.target[j] = [get()?, get()?];
    }
    if it.next().is_some() {
        return Err("extra");
    }
    let mut t = Metrics::default();
    let mut open = 0;
    let before = Instant::now();
    if matches!(action, "ram" | "admit") {
        if cap != 16 || mode < 2 {
            return Err("temporary");
        }
        approved(pin)?;
        let next = req.search(pin, b, out, &mut t)?;
        if action == "admit" {
            nominate(&next, history, out)?;
        }
    } else if mode < 2 {
        if !pin.is_empty() || action != "save" {
            return Err("unexpected grant");
        }
        req.search("", b, out, &mut t)?;
    } else {
        let mut error = None;
        let result = journal::transaction(name, b, action, |old, b| {
            let body = journal::projection(old)?;
            if body != pin {
                return Err(std::io::Error::other("grant"));
            }
            open = before.elapsed().as_nanos();
            let state = req.search(pin, b, out, &mut t).map_err(|e| {
                error = Some(e);
                std::io::Error::other(e)
            })?;
            Ok((state != pin).then(|| journal::seal(&state)))
        });
        result.map_err(|_| error.unwrap_or("journal rejected"))?;
    }
    let storage = before.elapsed().as_nanos() - open - t.planning;
    let Metrics {
        look,
        solve,
        planning,
        hits,
        wide,
        calls,
        evicted,
    } = t;
    writeln!(out," R {calls} {hits} {wide} {evicted} {open} {look} {solve} {planning} {storage} 980000 {} {}",rss()?,start.elapsed().as_nanos()).map_err(|_|"trace")
}
// Projections are supplied by the trusted detached checker. Never treat a
// syntactically valid projection or the file checksum as a mathematical proof.
fn approved(body: &str) -> Result<Vec<Record>> {
    let records = decode(body, 16)?;
    if encode(&records)? != body {
        return Err("canonical");
    }
    Ok(records)
}

fn publish(
    name: &str,
    action: &str,
    data: &str,
    b: &mut Budget,
    start: Instant,
    out: &mut Vec<u8>,
) -> Result<()> {
    let (old, next) = data.split_once('\n').ok_or("pins")?;
    let a = approved(old)?;
    let d = approved(next)?;
    if d.is_empty()
        || a.iter()
            .any(|x| d.iter().any(|y| x.key == y.key && x.rect != y.rect))
    {
        return Err("conflict");
    }
    let auth = start.elapsed().as_nanos();
    let t = Instant::now();
    let body = journal::seal(next);
    let bytes = body.len() * usize::from(old != next);
    let digest = t.elapsed().as_nanos();
    let t = Instant::now();
    let mut sync = journal::Sync::default();
    journal::measured(
        name,
        b,
        action,
        |raw, _| {
            if journal::projection(raw)? != old {
                return Err(std::io::Error::other("grant"));
            }
            Ok((old != next).then_some(body))
        },
        &mut sync,
    )
    .map_err(|_| "batch")?;
    writeln!(
        out,
        "B13 {bytes} {} {} {auth} {digest} {} 980000 {} {}",
        sync.calls,
        sync.ns,
        t.elapsed().as_nanos(),
        rss()?,
        start.elapsed().as_nanos()
    )
    .map_err(|_| "trace")
}

// Cost policy can nominate records for retention only. It cannot approve them.
fn nominate(next: &str, history: &str, out: &mut Vec<u8>) -> Result<()> {
    let mut words = history.split_whitespace();
    let left = number(&mut words)?;
    let n = number(&mut words)?;
    if !(0..=16).contains(&left) || !(0..=4).contains(&n) {
        return Err("history");
    }
    let rows = approved(next)?;
    let size = rows.len() as i128;
    let mut count = [0i128; 16];
    for _ in 0..n {
        let field = number(&mut words)?;
        let mut seen = 0u16;
        for _ in 0..4 {
            let q = Domain {
                field,
                x: number(&mut words)?,
                y: number(&mut words)?,
                d: number(&mut words)?,
                k: 320,
            };
            if !q.valid() {
                return Err("context");
            }
            for (i, r) in rows.iter().enumerate() {
                if r.key.covers(Domain { k: r.key.k, ..q }) && seen & (1 << i) == 0 {
                    count[i] += 1;
                    seen |= 1 << i;
                }
            }
        }
    }
    if words.next().is_some() {
        return Err("history length");
    }
    let mut mask = 0u16;
    for (i, s) in count.iter().enumerate().take(rows.len()) {
        if 7 * left * s * s * size > n * n * (3 * size + 40) {
            mask |= 1 << i
        }
    }
    write!(out, " A {mask}").map_err(|_| "log")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn containment() {
        let p = Domain {
            field: 1,
            x: 256,
            y: 240,
            k: 320,
            d: 4,
        };
        assert!(p.covers(Domain { x: 260, d: 0, ..p }));
        assert!(!p.covers(Domain { x: 260, d: 1, ..p }));
        assert!(!p.covers(Domain { field: 0, ..p }));
        assert!(!p.covers(Domain { k: 368, ..p }));
        assert!(decode("F12.0", 16).is_err());
    }
    #[test]
    fn corrupt() {
        let r = Record {
            key: Domain {
                field: 0,
                x: 400,
                y: 500,
                d: 0,
                k: 320,
            },
            rect: [-1, 1, 0, 0],
        };
        assert!(decode(&encode(&[r, r]).unwrap(), 16).is_err());
        assert!(
            decode(
                &encode(&[Record {
                    rect: [3, 2, 0, 0],
                    ..r
                }])
                .unwrap(),
                16
            )
            .is_err()
        );
    }
}

#[test]
fn admission_is_not_authorization() {
    let mut output = vec![];
    assert!(nominate("", "17 0", &mut output).is_err());
    assert!(nominate("", "2 1 2 1", &mut output).is_err());
    assert!(approved(TAG).is_err());
    assert!(nominate("", "4 0", &mut output).is_ok());
    assert_eq!(output, b" A 0");
}
