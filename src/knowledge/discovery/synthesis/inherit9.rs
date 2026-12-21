//! C9: private, root-local proof objects. Only checked constructors can create a law.
use super::*;
#[path = "native.rs"]
mod native;
use crate::universe::{Event, Progress, Stage};
type Row = [i64; 8];
type Table = [Row; 4];
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
struct Key {
    block: usize,
    c: usize,
    law: usize,
    units: usize,
    tolerance: usize,
    revision: usize,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
struct Query {
    key: [Key; 2],
    env: usize,
    goal: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    Zero,
    Identity,
    Interval,
    Prefix,
    Top,
    Converged,
    Duplicate,
}
impl Rule {
    fn holds<T: Ord + From<i32>>(self, x: T, y: T) -> bool {
        match self {
            Self::Zero | Self::Converged => x == T::from(0),
            Self::Identity => x == T::from(1),
            Self::Duplicate => x == y,
            Self::Interval => x < y,
            Self::Prefix | Self::Top => x > y,
        }
    }
}
fn loss(k: Key, i: usize, e: usize) -> i64 {
    let (a, b, d, l, c) = (
        i as i64 + 1,
        e as i64,
        k.block as i64,
        k.law as i64,
        k.c as i64,
    );
    (1..=12)
        .map(|x| (a * x + b * (x + d + 1) + l * b * b - c * x - d).pow(2))
        .sum::<i64>()
        * i64::from(c != 0)
}
fn reference(k: Key, i: usize, e: usize) -> i64 {
    let p = (i + 1 + e) as i64 - k.c as i64;
    let q = (e * (k.block + 1) + k.law * e * e) as i64 - k.block as i64;
    if k.c == 0 {
        0
    } else {
        650 * p * p + 156 * p * q + 12 * q * q
    }
}
fn column(k: Key, e: usize) -> Row {
    std::array::from_fn(|i| loss(k, i, e))
}
fn value(t: &Table, degree: usize, i: usize, e: usize) -> i64 {
    if degree == 3 {
        return t[e][i];
    }
    if Rule::Zero.holds(e as i64, 0) {
        return t[0][i];
    }
    if Rule::Identity.holds(e as i64, 0) {
        return t[1][i];
    }
    let z = e as i64;
    let line = t[0][i] + z * (t[1][i] - t[0][i]);
    if degree == 1 {
        line
    } else {
        line + z * (z - 1) / 2 * (t[2][i] - 2 * t[1][i] + t[0][i])
    }
}
#[derive(Clone, Copy)]
struct Proof {
    key: Key,
    origin: usize,
    degree: usize,
    grid: Table,
}
#[derive(Default)]
struct Timing {
    lookup: u128,
    check: u128,
    discovery: u128,
    validation: u128,
    store: u128,
    reuse: u128,
    invalidation: u128,
    maintenance: u128,
}
fn prove(
    k: Key,
    origin: usize,
    learn: bool,
    p: &mut Progress,
    time: &mut Timing,
    log: &mut Vec<u8>,
) -> Result<Proof> {
    p.enter(Stage::Candidates)?;
    let now = Instant::now();
    let grid: Table = std::array::from_fn(|e| column(k, e));
    time.discovery += now.elapsed().as_nanos();
    p.enter(Stage::Reference)?;
    let now = Instant::now();
    // Check against closed sums, not the sample loop used to form the proposal.
    for (e, row) in grid.iter().enumerate() {
        for (i, &y) in row.iter().enumerate() {
            if y != reference(k, i, e) {
                return Err("reference");
            }
        }
    }
    let mut degree = 3;
    if learn {
        'degree: for d in 1..=2 {
            for e in 0..4 {
                for i in 0..8 {
                    let pred = value(&grid, d, i, e);
                    let actual = reference(k, i, e);
                    if pred != actual {
                        write!(log, " X {} {d} {i} {e} {pred} {actual}", k.block)
                            .map_err(|_| "log")?;
                        continue 'degree;
                    }
                }
            }
            degree = d;
            break;
        }
    }
    time.validation += now.elapsed().as_nanos();
    Ok(Proof {
        key: k,
        origin,
        degree,
        grid,
    })
}
#[derive(Clone, Copy, Default)]
struct Answer {
    mask: u16,
    total: i64,
    first: usize,
    minimum: i64,
    terms: usize,
}
fn rank(q: Query, mode: usize, rows: [Option<Row>; 2]) -> Answer {
    let get = |d: usize, i: usize| rows[d].map_or_else(|| loss(q.key[d], i, q.env), |r| r[i]);
    let mut result = Answer::default();
    if mode != 0 && q.goal == 1 && q.key.iter().all(|k| k.c == 0) && Rule::Interval.holds(0, 100) {
        return result;
    }
    let mut order: [(i64, usize); 8] = std::array::from_fn(|i| (0, i));
    if mode == 1 {
        for (x, i) in &mut order {
            *x = get(0, *i)
        }
        result.terms = 8;
        order.sort_unstable();
    }
    let count = if q.goal == 0 { 2 } else { 1 };
    let mut best = [(i64::MAX, 8); 2];
    for (prefix, i) in order {
        let a = if mode == 1 {
            prefix
        } else {
            result.terms += 1;
            get(0, i)
        };
        let limit = if q.goal == 1 { 8000 } else { best[count - 1].0 };
        let rule = if q.goal == 1 { Rule::Prefix } else { Rule::Top };
        if mode != 0 && rule.holds(a, limit) {
            if mode == 1 {
                break;
            }
            continue;
        }
        let b = get(1, i);
        result.terms += 1;
        let score = a + b;
        if q.goal == 1 {
            if (100..=8000).contains(&score) {
                result.mask |= 1 << i;
                result.total += score
            }
        } else {
            if (score, i) < best[0] {
                best[1] = best[0];
                best[0] = (score, i)
            } else if (score, i) < best[1] {
                best[1] = (score, i)
            }
            if mode != 0 && mode != 1 && count == 1 && Rule::Converged.holds(score, 0) {
                break;
            }
        }
    }
    if q.goal != 1 {
        result.first = best[0].1;
        result.minimum = best[0].0;
        for &(v, i) in &best[..count] {
            result.mask |= 1 << i;
            result.total += v
        }
    }
    result
}
#[derive(Default, Clone, Copy)]
struct Node {
    ancestors: u32,
    visible: u64,
    last: [Option<(Key, usize, Row)>; 2],
    answer: Option<(Query, Answer)>,
}
struct Archive {
    nodes: [Node; 33],
    proofs: [Option<Proof>; 64],
}
impl Archive {
    fn lookup(&self, mut mask: u64, key: Key, time: &mut Timing) -> Option<Proof> {
        let t = Instant::now();
        let mut ans = None;
        for _ in 0..64 {
            if mask == 0 {
                break;
            }
            let j = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            if let Some(proof) = self.proofs[j] {
                let c = Instant::now();
                let ok = proof.key == key && proof.origin == j / 2 + 1 && j % 2 == key.block;
                time.check += c.elapsed().as_nanos();
                if ok {
                    ans = Some(proof);
                    break;
                }
            }
        }
        time.lookup += t.elapsed().as_nanos();
        ans
    }
}
fn dependencies(old: Key, k: Key) -> usize {
    [
        old.c != k.c,
        old.law != k.law,
        old.units != k.units,
        old.tolerance != k.tolerance,
        old.revision != k.revision,
    ]
    .into_iter()
    .enumerate()
    .map(|(i, v)| usize::from(v) << i)
    .sum()
}
#[derive(Clone, Copy)]
struct Job {
    q: Query,
    id: usize,
    parents: [usize; 2],
    mode: usize,
}
impl Archive {
    fn invest(&self, history: u32, key: Key, mode: usize) -> bool {
        let mut prior = 0;
        let mut recent = 0;
        let mut age = 0;
        let mut last = false;
        for j in (0..32).rev() {
            if history & (1 << j) == 0 {
                continue;
            }
            if let Some((old, _, _)) = self.nodes[j + 1].last[key.block] {
                if age == 0 {
                    last = old == key
                }
                if old == key {
                    prior += 1;
                    recent += usize::from(age < 5)
                }
                age += 1;
            }
        }
        let paid = prior * (8 - 1) >= 32 + 8 + 2;
        match mode {
            7 => prior >= 3,
            8 => paid,
            9 => recent >= 3,
            10 => paid && recent >= 2 && last,
            _ => true,
        }
    }
    fn encounter(
        &mut self,
        job: Job,
        p: &mut Progress,
        log: &mut Vec<u8>,
        time: &mut Timing,
    ) -> Result<Answer> {
        let Job {
            q,
            id,
            parents: [left, right],
            mode,
        } = job;
        let t = Instant::now();
        p.enter(Stage::Initialization)?;
        let a = self.nodes[left];
        let b = self.nodes[right];
        let mut node = Node {
            ancestors: a.ancestors | b.ancestors | (1 << (id - 1)),
            visible: a.visible,
            ..Default::default()
        };
        // Independent occurrences stay in their original branches. Merge only references.
        let mut added = if Rule::Duplicate.holds(left as i64, right as i64) {
            0
        } else {
            b.visible & !a.visible
        };
        for _ in 0..64 {
            if added == 0 {
                break;
            }
            let j = added.trailing_zeros() as usize;
            added &= added - 1;
            let k = self.proofs[j].ok_or("dangling")?.key;
            if self.lookup(a.visible, k, time).is_none() {
                node.visible |= 1 << j
            }
        }
        let mut staged = [None; 2];
        let mut rows = [None; 2];
        time.maintenance += t.elapsed().as_nanos();
        p.enter(Stage::Materialization)?;
        let previous = [a, b]
            .into_iter()
            .filter_map(|x| x.answer)
            .find(|(query, _)| *query == q);
        let result = if mode == 2
            && let Some((_, mut hit)) = previous
        {
            hit.terms = 0;
            write!(log, " M").map_err(|_| "log")?;
            hit
        } else {
            for d in 0..2 {
                let key = q.key[d];
                let t = Instant::now();
                let diff = a.last[d].map_or(0, |(old, _, _)| dependencies(old, key));
                time.invalidation += t.elapsed().as_nanos();
                let mut origin = 0;
                let mut degree = 0;
                let route = if mode != 0 && Rule::Zero.holds(key.c as i64, 0) {
                    rows[d] = Some([0; 8]);
                    "Z"
                } else if matches!(mode, 3 | 6..=10) {
                    let found = self.lookup(node.visible, key, time);
                    if found.is_none()
                        && mode >= 7
                        && !self.invest(a.ancestors | b.ancestors, key, mode)
                    {
                        "F"
                    } else {
                        let proof = if let Some(proof) = found {
                            proof
                        } else {
                            let proof = prove(key, id, mode >= 6, p, time, log)?;
                            staged[d] = Some(proof);
                            proof
                        };
                        origin = proof.origin;
                        degree = proof.degree;
                        let t = Instant::now();
                        rows[d] = Some(std::array::from_fn(|i| {
                            value(&proof.grid, degree, i, q.env)
                        }));
                        time.reuse += t.elapsed().as_nanos();
                        if found.is_some() {
                            "R"
                        } else if diff != 0 {
                            "C"
                        } else {
                            "N"
                        }
                    }
                } else if mode == 4 {
                    let existing = [a, b]
                        .into_iter()
                        .filter_map(|n| n.last[d])
                        .find(|(k, e, _)| *k == key && *e == q.env);
                    rows[d] = Some(existing.map_or_else(|| column(key, q.env), |z| z.2));
                    if existing.is_some() { "H" } else { "P" }
                } else {
                    "F"
                };
                node.last[d] = Some((key, q.env, rows[d].unwrap_or_default()));
                write!(log, " {route} {diff} {origin} {degree}").map_err(|_| "log")?;
            }
            p.enter(Stage::Computation)?;
            rank(q, mode, rows)
        };
        node.answer = Some((q, result));
        p.enter(Stage::Publication)?;
        let t = Instant::now();
        for (d, proof) in staged.into_iter().enumerate() {
            if let Some(v) = proof {
                let j = 2 * (id - 1) + d;
                self.proofs[j] = Some(v);
                node.visible |= 1u64 << j;
            }
        }
        self.nodes[id] = node;
        time.store += t.elapsed().as_nanos();
        Ok(result)
    }
}
fn empty() -> Archive {
    Archive {
        nodes: [Node::default(); 33],
        proofs: [None; 64],
    }
}
fn parse_job(words: &mut std::str::SplitWhitespace<'_>, id: usize, mode: usize) -> Result<Job> {
    let mut num = |max| {
        words
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|v| *v <= max)
            .ok_or("scope")
    };
    let parents = [num(id - 1)?, num(id - 1)?];
    let (env, goal, units, tolerance, revision) = (num(4)?, num(4)?, num(1)?, num(1)?, num(2)?);
    let mut key = |block| -> Result<Key> {
        Ok(Key {
            block,
            c: num(31)?,
            law: num(1)?,
            units,
            tolerance,
            revision,
        })
    };
    let mut q = Query {
        key: [key(0)?, key(1)?],
        env,
        goal,
    };
    if goal == 4 {
        q.key[1].c = 0;
    }
    Ok(Job {
        q,
        id,
        parents,
        mode,
    })
}
pub(super) fn run(raw: &[u8]) -> Result<()> {
    root(980000, |b, start, out| {
        if let Some(packet) = raw.strip_prefix(b"G12 ") {
            return native::run(
                std::str::from_utf8(packet).map_err(|_| "packet")?,
                b,
                start,
                out,
            );
        }
        let mut words = std::str::from_utf8(raw)
            .map_err(|_| "packet")?
            .split_whitespace();
        let mode = words
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|v| *v <= 10)
            .ok_or("policy")?;
        let owner = Registry::new()?.intern(Environment::classical(Units::Normalized))?;
        let (snapshot, rev, mask) = local_snapshot(owner)?;
        let mut db = empty();
        write!(out, "C9 {snapshot} {rev} {mask}").map_err(|_| "trace")?;
        let mut count = 0;
        let mut event = Event::Resolved;
        for id in 1..=32 {
            if words.clone().next().is_none() {
                break;
            }
            b.charge(0)?;
            let job = parse_job(&mut words, id, mode)?;
            if job.q.env == 4 {
                write!(out, " @ {id} U").map_err(|_| "trace")?;
                count = id;
                event = Event::NoEligible;
                break;
            }
            let mut time = Timing::default();
            let mut progress = Progress::default();
            let t = Instant::now();
            write!(out, " @ {id}").map_err(|_| "trace")?;
            let r = db.encounter(job, &mut progress, out, &mut time)?;
            let ns = t.elapsed().as_nanos();
            let Timing {
                lookup,
                check,
                discovery,
                validation,
                store,
                reuse,
                invalidation,
                maintenance,
            } = time;
            write!(out," = {} {} {} {} {} {} {} : {lookup} {check} {discovery} {validation} {store} {reuse} {invalidation} {maintenance} {ns}",r.mask,r.total,r.first,r.minimum,r.terms,db.nodes[id].visible,progress.reached).map_err(|_|"trace")?;
            count = id;
        }
        if count == 0 || words.next().is_some() {
            return Err("packet length");
        }
        writeln!(
            out,
            " {:?} 980000 {} {}",
            event,
            rss()?,
            start.elapsed().as_nanos()
        )
        .map_err(|_| "trace")
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted() {
        for stage in [
            Stage::Initialization,
            Stage::Materialization,
            Stage::Candidates,
            Stage::Reference,
            Stage::Computation,
            Stage::Publication,
        ] {
            for cancel in [true, false] {
                let mut db = empty();
                let mut log = Vec::new();
                let mut timing = Timing::default();
                let mut words = "0 0 1 0 0 0 1 5 0 7 0 1 0 2 0 0 0 1 5 0 8 1".split_whitespace();
                let first = parse_job(&mut words, 1, 6).unwrap();
                let next = parse_job(&mut words, 2, 6).unwrap();
                let a = db
                    .encounter(first, &mut Progress::default(), &mut log, &mut timing)
                    .unwrap();
                let mut p = Progress {
                    stop: Some(stage.label()),
                    deny: (!cancel).then_some(stage.label()),
                    ..Default::default()
                };
                let err = db
                    .encounter(next, &mut p, &mut log, &mut timing)
                    .err()
                    .unwrap();
                assert_eq!(
                    Event::classify(err),
                    if cancel {
                        Event::Cancelled
                    } else {
                        Event::Exhausted
                    }
                );
                assert_eq!(db.nodes[1].answer.unwrap().1.total, a.total);
                assert!(db.nodes[2].answer.is_none());
                assert_eq!(db.proofs.iter().flatten().count(), 2);
            }
        }
    }
    #[test]
    fn every_score() {
        for block in 0..2 {
            for c in 0..32 {
                for law in 0..2 {
                    let k = Key {
                        block,
                        c,
                        law,
                        units: 0,
                        revision: 1,
                        tolerance: 0,
                    };
                    for e in 0..4 {
                        for i in 0..8 {
                            assert_eq!(loss(k, i, e), reference(k, i, e))
                        }
                    }
                }
            }
        }
    }
}
