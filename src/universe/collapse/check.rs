//! Bounded witness checker. Does not invoke the scheduler or formation predicate.
mod account;
mod schema;
use super::*;
use crate::knowledge::Portable;
const BAD: &str = "invalid collapse witness";
fn require(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(BAD) }
}
fn int(x: &str) -> Result<usize> {
    x.parse().ok().filter(|&v| v <= 1_000_000).ok_or(BAD)
}
fn part(s: &str, i: usize) -> Result<&str> {
    s.split_whitespace().nth(i).ok_or(BAD)
}
fn num(s: &str, i: usize) -> Result<usize> {
    int(part(s, i)?)
}
fn val<'a>(s: &'a str, k: &str) -> Result<&'a str> {
    s.split_whitespace()
        .filter_map(|w| w.split_once('='))
        .find(|p| p.0 == k)
        .map(|p| p.1)
        .ok_or(BAD)
}
fn n(s: &str, k: &str) -> Result<usize> {
    int(val(s, k)?)
}
fn real(s: &str, k: &str) -> Result<f64> {
    crate::finite(val(s, k)?.parse().map_err(|_| BAD)?)
}
fn mask(x: &str) -> Result<u32> {
    x.parse()
        .ok()
        .filter(|&v| v != 0 && v < 1 << MAX)
        .ok_or(BAD)
}
fn take<const K: usize>(b: &mut &[u8]) -> Result<[u8; K]> {
    let (x, t) = b.split_first_chunk().ok_or(BAD)?;
    *b = t;
    Ok(*x)
}
fn key(b: &mut &[u8], ns: [u8; 16]) -> Result<usize> {
    require(take(b)? == ns)?;
    let id = u64::from_be_bytes(take(b)?);
    require(id < MAX as u64 && id != 15 && u32::from_be_bytes(take(b)?) == 1)?;
    Ok(id as usize)
}
#[derive(Default, Clone, Copy)]
struct Row {
    data: [u64; N],
    rate: u64,
    pair: (usize, usize),
    leaves: u32,
    work: u64,
    error: f64,
}
impl Row {
    fn support(&self) -> u32 {
        self.data.iter().enumerate().fold(0, |m, (i, x)| {
            m | ((f64::from_bits(*x).abs() > 1e-10) as u32) << i
        })
    }
}
// Identity verification needs exact coefficients, in addition to the direct sample sum.
fn spectral_sum(a: &Row, b: &Row) -> Result<([u64; N], f64)> {
    use crate::spectral::{C, Method, Transform, relative};
    let mut tr = Transform::new(N)?;
    let mut meter = Meter::new(192, WALL);
    let x = a.data.map(|z| C(f64::from_bits(z), 0.));
    let y = b.data.map(|z| C(f64::from_bits(z), 0.));
    let mut bins = [C::default(); N];
    bins.copy_from_slice(tr.apply(&x, Method::Fft, false, &mut meter)?);
    let ys = tr.apply(&y, Method::Fft, false, &mut meter)?;
    let mut reference = x;
    for i in 0..N {
        bins[i] = bins[i] + ys[i];
        reference[i] = x[i] + y[i];
    }
    let z = tr.apply(&bins, Method::Fft, true, &mut meter)?;
    Ok((
        std::array::from_fn(|i| z[i].0.to_bits()),
        relative(&reference, z, 1.)?,
    ))
}
fn dictionary(t: &str, mut b: &[u8]) -> Result<([Row; MAX], usize)> {
    let mut lines = t.lines();
    let header = lines.next().ok_or(BAD)?;
    let ns = u128::from_str_radix(part(header, 3)?, 16)
        .map_err(|_| BAD)?
        .to_be_bytes();
    let env = Portable::parse(part(lines.next().ok_or(BAD)?, 1)?)?;
    let mut model = Environment::classical(crate::kernel::Units::Normalized);
    if part(header, 2)?.starts_with("g4-gravity-") {
        model.physical.gravity = Some(4.)
    }
    require(env == model.encode()?)?;
    let mut rows = [Row::default(); MAX];
    if b.is_empty() {
        return Ok((rows, 0));
    }
    require(take::<4>(&mut b)? == *b"GLB\x01")?;
    let len = take::<1>(&mut b)?[0] as usize;
    require(len < MAX)?;
    for i in 0..len {
        let id = key(&mut b, ns)?;
        require(id == i + usize::from(i >= 15))?;
        let size = take::<1>(&mut b)?[0] as usize;
        let (src, tail) = b.split_at_checked(size).ok_or(BAD)?;
        b = tail;
        let h = take::<79>(&mut b)?;
        require(
            &h[..14] == b"GDS\x01\x01\0\0\0\x10\x01\0\0\0\x01"
                && h[22..30] == [0; 8]
                && &h[30..] == env.bytes(),
        )?;
        let mut r = Row {
            rate: u64::from_be_bytes(h[14..22].try_into().map_err(|_| BAD)?),
            ..Row::default()
        };
        for x in &mut r.data {
            *x = crate::finite(f64::from_be_bytes(take(&mut b)?))?.to_bits()
        }
        if id < 15 {
            require(
                src == b"impulse"
                    && take::<1>(&mut b)? == [0]
                    && r.rate == if id >= 13 { 128f64 } else { 256f64 }.to_bits(),
            )?;
            for (k, &x) in r.data.iter().enumerate() {
                require(x == f64::from(k == if id == 12 { 11 } else { id }).to_bits())?
            }
            r.leaves = 1 << id;
        } else {
            require(
                src == b"sum"
                    && take::<2>(&mut b)? == [1, 1]
                    && u64::from_be_bytes(take(&mut b)?) == (id - 15) as u64,
            )?;
            let (a, c) = (key(&mut b, ns)?, key(&mut b, ns)?);
            require(a < c && c < id && r.rate == rows[a].rate && r.rate == rows[c].rate)?;
            r.pair = (a, c);
            let (x, y) = (rows[a].leaves, rows[c].leaves);
            if x != 0 && y != 0 && x & y == 0 {
                r.leaves = x | y
            }
            r.error = f64::from_be_bytes(take(&mut b)?);
            r.work = u64::from_be_bytes(take(&mut b)?);
            require((0.0..=model.numerical.tolerance).contains(&r.error) && r.work <= 4096)?;
            let (bytes, residual) = spectral_sum(&rows[a], &rows[c])?;
            require(bytes == r.data && residual.to_bits() == r.error.to_bits())?;
            for j in 0..N {
                let sum = f64::from_bits(rows[a].data[j]) + f64::from_bits(rows[c].data[j]);
                require((sum - f64::from_bits(r.data[j])).abs() <= 1e-10)?
            }
        }
        rows[id] = r;
    }
    require(b.is_empty())?;
    Ok((rows, len.saturating_sub(15)))
}
#[derive(Clone, Copy, Default)]
struct Group {
    rev: usize,
    bits: u32,
    epoch: usize,
}
const GROUPS: usize = MAX * EPOCHS + 1;
#[derive(Default)]
struct Decision {
    job: usize,
    bits: u32,
    fresh: usize,
    reason: &'static str,
    done: usize,
    useful: usize,
    spent: usize,
    retained: usize,
}
pub(crate) fn audit(t: &str, b: &[u8]) -> Result<()> {
    profile(t, b).map(|_| ())
}
/// Component timings in ns. Use invariants for complete ledger verification.
pub fn profile(t: &str, b: &[u8]) -> Result<[u128; 4]> {
    require(b.len() <= 32768)?;
    let start = Instant::now();
    let header = schema::parse(t)?;
    let parsed = start.elapsed().as_nanos();
    let (rows, count) = dictionary(t, b)?;
    let math = start.elapsed().as_nanos();
    account::reconcile(t, &header, &rows)?;
    let accounts = start.elapsed().as_nanos();
    lifecycle(t, &rows, count)?;
    let ended = start.elapsed();
    require(ended < WALL)?;
    Ok([
        parsed,
        math - parsed,
        accounts - math,
        ended.as_nanos() - accounts,
    ])
}
fn lifecycle(t: &str, rows: &[Row; MAX], count: usize) -> Result<()> {
    let arm = part(t.lines().next().ok_or(BAD)?, 2)?;
    let p = policy(arm)?.ok_or(BAD)?;
    let local = !matches!(
        p,
        "random" | "spatial" | "direct" | "typed" | "radius" | "hybrid" | "complement"
    );
    let mut edges = buffer(QUEUE)?;
    let mut groups = [Group::default(); GROUPS];
    let (mut epoch, mut population, mut coverage, mut commits, mut jobs, mut ops, mut highest) =
        (0, 0u32, 0u32, 0, 0, 0, 0);
    let mut decision = Decision::default();
    let mut last_feature = 0;
    let mut hits = 0u8;
    let mut features = 0;
    let mut attempts = 0;
    let mut acquired = 0;
    let mut first = [0; 2];
    let mut pending = 0;
    let mut dissolved = 0;
    let mut transitions = 0;
    let mut last_work = 0;
    let mut pending_cost = 0;
    let mut failed = false;
    let mut failed_cost = 0;
    let mut published_cost = 0;
    let end = t.lines().last().ok_or(BAD)?;
    let mut formed = 0;
    let mut scheduler = 0;
    let ledger = t.lines().find(|l| l.starts_with("ledger ")).ok_or(BAD)?;
    let event = t.lines().find(|l| l.starts_with("event ")).ok_or(BAD)?;
    let interrupted = matches!(
        val(event, "stage")?,
        "formation" | "materialization" | "computation" | "reference" | "publication"
    );

    let mut lines = t.lines().peekable();
    while let Some(l) = lines.next() {
        let tag = part(l, 0)?;
        if pending_cost != 0 {
            require(tag == "attempt")?;
        }
        match tag {
            "dissolve" => {
                let g = groups.get_mut(num(l, 1)?).ok_or(BAD)?;
                require(g.bits != 0 && num(l, 2)? == g.rev)?;
                g.bits = 0;
                dissolved += 1;
            }
            "attempt" => {
                let work = n(l, "work")?;
                let bytes = n(l, "bytes")?;
                require(
                    pending_cost != 0
                        && part(l, 1)?.parse::<usize>().ok() == Some(decision.job)
                        && work >= pending_cost
                        && work <= 4096
                        && bytes <= 936
                        && last_work + work == n(l, "end")?,
                )?;
                last_work += work;
                acquired += bytes;
                if failed {
                    failed_cost = work;
                } else {
                    published_cost += work - MAX - 64;
                }
                decision.spent += work;
                pending_cost = 0;
                if pending != 0 {
                    first[pending - 1] = last_work;
                    pending = 0;
                }
            }
            "graph" => {
                require(
                    coverage == population
                        && features == coverage
                        && num(l, 1)? == epoch + 1
                        && epoch < EPOCHS,
                )?;
                epoch += 1;
                ops = 0;
                last_feature = 0;
                coverage = 0;
                features = 0;
                population = mask(part(l, 2)?)?;
                require(population == (0x7fff | (((1u32 << commits) - 1) << 16)))?;
                edges.clear();
                for pair in l.split_whitespace().skip(3) {
                    let (a, c) = pair.split_once('-').ok_or(BAD)?;
                    let (i, j) = (int(a)?, int(c)?);
                    require(
                        i < j
                            && j < MAX
                            && population & (1 << i) != 0
                            && population & (1 << j) != 0
                            && rows[i].rate == rows[j].rate
                            && edges.len() < QUEUE
                            && !edges.contains(&(i, j)),
                    )?;
                    edges.push((i, j))
                }
            }
            "cluster" => {
                let id = num(l, 1)?;
                let rev = num(l, 2)?;
                let bits = mask(part(l, 3)?)?;
                require(
                    id > 0
                        && id < GROUPS
                        && epoch > 0
                        && bits & !population == 0
                        && bits & coverage == 0
                        && n(l, "age")? == rev,
                )?;
                let best = groups
                    .iter()
                    .enumerate()
                    .filter(|(_, g)| g.epoch + 1 == epoch && g.bits & bits != 0)
                    .max_by_key(|(k, g)| ((g.bits & bits).count_ones(), std::cmp::Reverse(*k)))
                    .map(|x| x.0);
                if let Some(k) = best {
                    transitions += (groups[k].bits ^ bits).count_ones() as usize;
                    require(id == k && rev == groups[k].rev + 1)?
                } else {
                    highest += 1;
                    require(id == highest && rev == 1)?
                }
                let mut connected = 1 << bits.trailing_zeros();
                for _ in 0..MAX {
                    let old = connected;
                    for &(i, j) in &edges {
                        let pair = (1 << i) | (1 << j);
                        if pair & connected != 0 {
                            connected |= pair
                        }
                    }
                    if old == connected {
                        break;
                    }
                }
                require(connected == bits)?;
                coverage |= bits;
                groups[id] = Group { rev, bits, epoch };
            }
            "features" => {
                let id = num(l, 1)?;
                let group = *groups.get(id).ok_or(BAD)?;
                require(group.epoch == epoch && group.bits != 0 && group.rev == num(l, 2)?)?;
                let bits = group.bits;
                require(features & bits == 0)?;
                features |= bits;
                last_feature = ops;
                let mut unique = 0;
                for i in members(bits) {
                    if !members(bits)
                        .take_while(|&j| j < i)
                        .any(|j| rows[i].data == rows[j].data && rows[i].rate == rows[j].rate)
                    {
                        unique += 1
                    }
                }
                let size = bits.count_ones() as usize;
                let (mut links, mut fresh, mut sum) = (0, 0, 0.);
                for &(i, j) in &edges {
                    if bits & (1 << i) == 0 {
                        continue;
                    }
                    links += 1;
                    let (a, c) = (rows[i].support(), rows[j].support());
                    if a != c && !rows[N..N + commits].iter().any(|r| r.pair == (i, j)) {
                        fresh += 1;
                        sum += (a ^ c).count_ones() as f64 / (a | c).count_ones() as f64
                    }
                }
                let density = (2 * links) as f64 / (size * (size - 1)).max(1) as f64;
                require(
                    n(l, "n")? == size
                        && n(l, "unique")? == unique
                        && n(l, "compatible")? == links
                        && n(l, "fresh")? == fresh
                        && real(l, "density")? == density
                        && real(l, "redundancy")? == 1. - unique as f64 / size as f64
                        && real(l, "complement")? == sum / fresh.max(1) as f64,
                )?;
                if !local {
                    continue;
                }
                let parent = lines.next().ok_or(BAD)?;
                let d = lines.next().ok_or(BAD)?;
                jobs += 1;
                require(
                    part(parent, 0)? == "parent"
                        && num(parent, 1)? == jobs
                        && n(parent, "bytes")? == 32768
                        && n(parent, "operations")? == 3,
                )?;
                let used = n(parent, "scheduler")?;
                require(
                    used > scheduler
                        && used + 30000 <= n(ledger, "scheduling")?
                        && n(parent, "spectral")? <= n(ledger, "spectral")?,
                )?;
                scheduler = used;
                last_work =
                    1_000_000usize.checked_sub(n(l, "remaining")?).ok_or(BAD)? + MAX + edges.len();
                require(last_work >= scheduler + n(parent, "spectral")?)?;
                let available = 500000usize
                    .checked_sub(n(parent, "scheduler")?)
                    .ok_or(BAD)?
                    .min(200000usize.checked_sub(n(parent, "spectral")?).ok_or(BAD)?);
                require(
                    part(d, 0)? == "decision"
                        && num(d, 1)? == jobs
                        && num(d, 2)? == id
                        && num(d, 3)? == group.rev
                        && part(d, 4)? == "Candidate"
                        && n(d, "available")? == available
                        && n(d, "slots")? + ops == 5
                        && n(d, "minimum")? == 3
                        && n(d, "quota")? == 12288
                        && n(d, "persistence")? == 2
                        && real(d, "density")? == 0.1,
                )?;
                let reason = if size < 3 {
                    "membership"
                } else if density < 0.1 {
                    "density"
                } else if group.rev < 2 {
                    "persistence"
                } else if 2 * unique < size {
                    "redundant"
                } else if fresh == 0 {
                    "no-complement"
                } else if ops >= 5 || available < 12288 {
                    "quota"
                } else {
                    ""
                };
                require(decision.job == 0)?;
                decision = Decision {
                    job: jobs,
                    bits,
                    fresh,
                    reason,
                    ..Decision::default()
                };
            }
            "close" => {
                require(
                    decision.job != 0
                        && num(l, 1)? == decision.job
                        && ((!decision.reason.is_empty() && part(l, 3)? == decision.reason)
                            || (decision.reason.is_empty()
                                && part(l, 3)? == "interruption"
                                && t.contains("stage=formation "))),
                )?;
                decision = Decision::default()
            }
            "open" => {
                require(
                    decision.job != 0
                        && num(l, 1)? == decision.job
                        && decision.reason.is_empty()
                        && mask(val(l, "members")?)? == decision.bits
                        && val(l, "operation")? == "1v1"
                        && n(l, "bytes")? == 32768
                        && n(l, "work")? == 12288
                        && val(l, "deadline")? == "parent",
                )?;
                formed += 1;
                attempts = 0;
                acquired = 0;
                decision.reason = "active"
            }
            "pair" if l.contains(" derive ") || l.contains(" failed ") => {
                let (i, j) = (num(l, 2)?, num(l, 3)?);
                require(i < j && j < MAX && j < N + commits && i != 15 && j != 15)?;
                if local {
                    require(!failed)?;
                    attempts += 1;
                    pending_cost = MAX + 64;
                    failed = l.contains(" failed ");
                    require(
                        attempts <= 3
                            && ops < 5
                            && !rows[N..N + commits].iter().any(|r| r.pair == (i, j)),
                    )?;
                    require(
                        decision.reason == "active"
                            && decision.bits & (1 << i) != 0
                            && decision.bits & (1 << j) != 0
                            && edges.contains(&(i, j))
                            && rows[i].support() != rows[j].support()
                            && num(l, 1)? == epoch,
                    )?
                }
                if l.contains(" failed ") {
                    require(
                        part(l, 6)? == "Add"
                            && t.lines()
                                .last()
                                .ok_or(BAD)?
                                .split(" population=")
                                .next()
                                .ok_or(BAD)?
                                .ends_with(l.split_once(" failed Add ").ok_or(BAD)?.1),
                    )?;
                    continue;
                }
                require(commits < count)?;
                let id = N + commits;
                let r = &rows[id];
                require(
                    num(l, 6)? == id
                        && part(l, 7)? == "Add"
                        && r.pair == (i, j)
                        && r.error == real(l, "err")?
                        && r.work == n(l, "work")? as u64,
                )?;
                commits += 1;
                ops += 1;
                decision.done += 1;
                if local {
                    pending_cost += r.work as usize + (id - N + 1) * N;
                }
                let flag = match r.leaves {
                    3 => 1,
                    7 => 2,
                    _ => 0,
                };
                if flag & !hits != 0 {
                    decision.useful += 1;
                    if local {
                        pending = flag as usize;
                    }
                    hits |= flag
                }
            }
            "return" => {
                require(
                    decision.reason == "active"
                        && num(l, 1)? == decision.job
                        && decision.done <= 3
                        && decision.done <= decision.fresh
                        && n(l, "published")? == decision.done
                        && n(l, "useful")? == decision.useful
                        && n(l, "spent")? == decision.spent
                        && n(l, "retained")? == acquired
                        && part(l, 3)?
                            == if decision.useful > 0 {
                                "convergent"
                            } else if decision.done > 0 {
                                "generative-candidate"
                            } else {
                                "evaporative"
                            }
                        && n(l, "spent")? + n(l, "unused")? == 12288,
                )?;
                decision.retained = n(l, "retained")?;
                let out = lines.next().ok_or(BAD)?;
                require(
                    part(out, 0)? == "outcome"
                        && num(out, 1)? == decision.job
                        && n(out, "remaining")? + decision.done == decision.fresh
                        && n(out, "retained_bytes")? == decision.retained
                        && n(out, "released_bytes")? + decision.retained == 32768
                        && n(out, "first")? == first[0]
                        && n(out, "second")? == first[1],
                )?;
                if part(l, 2)? == "Completed" {
                    require(
                        decision.done
                            == decision
                                .fresh
                                .min(3)
                                .min(5usize.checked_sub(last_feature).ok_or(BAD)?),
                    )?;
                    require(!failed && attempts == decision.done)?;
                    require(
                        part(out, 2)?
                            == if decision.done == decision.fresh {
                                "NoEligible"
                            } else {
                                "EventLimit"
                            },
                    )?;
                } else {
                    require(
                        failed && part(out, 2)? == part(event, 1)? && attempts == decision.done + 1,
                    )?;
                }
                require(matches!(
                    (part(l, 2)?, part(out, 2)?),
                    ("Completed", "EventLimit" | "NoEligible")
                        | ("Exhausted", "Exhausted")
                        | ("Cancelled", "Cancelled")
                        | ("Failed", "Numerical" | "Invalid" | "Internal")
                ))?;
                decision = Decision::default()
            }
            "decision" | "parent" | "outcome" => return Err(BAD),
            _ => (),
        }
    }
    if let Some(l) = t.lines().find(|l| l.starts_with("summary ")) {
        require(
            n(l, "transitions")? == transitions
                && n(l, "formed")? == highest
                && n(l, "dissolved")? == dissolved
                && dissolved == highest
                && (!local || (n(l, "first")? == first[0] && n(l, "second")? == first[1]))
                && n(l, "candidates")? == jobs
                && n(l, "admitted")? == formed
                && n(l, "rejected")? + formed == jobs
                && n(l, "local")? == if local { commits } else { 0 },
        )?;
    } else {
        require(epoch == 0 && count == 0)?
    }
    if local {
        require(
            n(event, "published_work")? == published_cost
                && n(event, "failed")? + n(event, "cancelled")? == failed_cost
                && (n(event, "cancelled")? > 0)
                    == (failed_cost > 0 && part(event, 1)? == "Cancelled"),
        )?;
    }
    require(
        n(end, "hits")? == usize::from(hits & 1 != 0)
            && n(end, "missed")? == usize::from(hits & 1 == 0),
    )?;
    require(
        pending_cost == 0
            && coverage == population
            && (interrupted || features == coverage)
            && decision.job == 0
            && commits == count,
    )
}

/// Evaluate only after the G4 record has independently verified. No scheduler
/// receives target indices. Classify content equality separately from ancestry.
pub(crate) fn score(t: &str, b: &[u8], target: &[f64; N]) -> Result<Option<(usize, usize, usize)>> {
    let (rows, count) = dictionary(t, b)?;
    for (id, row) in rows.iter().enumerate().skip(N).take(count) {
        if row.rate == 256f64.to_bits()
            && row
                .data
                .iter()
                .zip(target)
                .all(|(&x, y)| (f64::from_bits(x) - y).abs() <= 1e-10)
        {
            return Ok(Some((id, row.pair.0, row.pair.1)));
        }
    }
    Ok(None)
}
