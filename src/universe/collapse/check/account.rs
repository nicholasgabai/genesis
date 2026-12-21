//! Reconstruct stage charges from dimensions, inventory and immutable receipts.
use super::*;
use schema::Header;
pub(super) fn reconcile(t: &str, h: &Header<'_>, rows: &[Row; MAX]) -> Result<()> {
    let p = policy(h.arm)?.ok_or(BAD)?;
    let simple = matches!(p, "spatial" | "random");
    let graph = !simple && p != "direct";
    let local = graph && !matches!(p, "typed" | "radius" | "complement" | "hybrid");
    let mut rng = Streams::new(
        h.seed,
        if h.arm.starts_with("g4-motion-") {
            "motion"
        } else {
            h.arm
        },
    );
    let mut w = World::new(&mut rng, h.arm, Instant::now())?;
    let mut labels: [usize; MAX] = std::array::from_fn(|i| i);
    if p == "permuted" {
        for i in (1..MAX).rev() {
            labels.swap(i, rng.draw(5) as usize % (i + 1));
        }
    }
    let mut carriers: [usize; MAX] = std::array::from_fn(|i| i);
    let mut roots: [u32; MAX] = std::array::from_fn(|i| 1 << i);
    let mut pos = [V::default(); MAX];
    let mut depth = [0; MAX];
    let (mut schedule, mut build, mut candidates, mut published, mut rejected, mut prepared) =
        (0usize, 0usize, 0usize, 0usize, 0usize, 0u32);
    let mut spectral = 0;
    let mut duplicate = 0;
    let mut validation_add = 0;
    let mut finished = false;
    let empty = Lab::new(N, Meter::new(0, WALL))?.bytes();
    let mut first = [0; 2];
    let mut edges = buffer::<(usize, usize, f64, f64)>(QUEUE)?;
    let mut lines = t.lines().skip(3).peekable();
    let mut epochs = 0;
    let mut failed = false;
    let mut initialized = false;
    let mut initial = None;
    let mut pair_cost = 0;
    let mut pair_bytes = 0;
    let mut unfinished = 0;
    let mut reached = if h.stage == "physics" { 3usize } else { 1usize };
    let mut feature_bits = 0u32;
    let mut published_work = 0;
    let mut cost_failed = 0;
    let mut pending_reject = buffer::<(usize, usize)>(QUEUE)?;
    let mut step_groups = buffer::<(usize, usize, u32)>(MAX)?;
    let mut sequence = buffer::<(u64, usize, usize)>(QUEUE)?;
    let mut feature_index = 0;
    let mut graph_done = false;
    while let Some(l) = lines.next() {
        match part(l, 0)? {
            "structure" => {
                require(
                    l == format!("structure v1 policy={p} labels={labels:?} storage={STORAGE}"),
                )?;
                for i in 0..N {
                    let o = w.object(i)?;
                    require(
                        lines.next()
                            == Some(
                                format!("root {i} {:?} {:?} payload={}", o.x, o.v, i < 15).as_str(),
                            ),
                    )?;
                }
                initialized = true;
                spectral = 1710;
                initial = Some(w.stats()?);
                if h.stage == "physics" {
                    schedule += 128;
                }
            }
            "step" => {
                epochs += 1;
                require(epochs <= 3 && initialized && !failed)?;
                schedule += 128;
                reached |= 6;
                for _ in 0..4 {
                    w.advance(false)?;
                }
                for (i, point) in pos.iter_mut().take(N).enumerate() {
                    let o = w.object(i)?;
                    *point = o.x;
                    let line = if i == 0 { l } else { lines.next().ok_or(BAD)? };
                    require(
                        line == format!(
                            "step {epochs} {i} {:?} eq3v1 Some(Vector({:?}))",
                            o.x,
                            o.momentum()?
                        ),
                    )?;
                }
                if h.stage == "candidates" && !t.contains("budget: candidates ") {
                    continue;
                }
                schedule += 992;
                if p == "direct" {
                    continue;
                }
                let before = schedule;
                schedule += 2112;
                if graph {
                    schedule += 3844;
                }
                let mut ranks = [0; N];
                for (idx, k) in w.order()?.into_iter().enumerate() {
                    ranks[k] = idx;
                }
                let mut ids = buffer(MAX)?;
                let mut bits = 0u32;
                for id in (0..N + published).filter(|&x| x != 15) {
                    ids.push(id);
                    bits |= 1 << id;
                    if id >= N && !matches!(p, "detached" | "midpoint") {
                        pos[id] = pos[carriers[id]];
                    }
                }
                ids.sort_unstable_by_key(|&i| {
                    (
                        match p {
                            "typed" => 0,
                            "detached" | "complement" => rows[i].support() as usize,
                            _ => ranks[carriers[i]],
                        },
                        labels[i],
                    )
                });
                edges.clear();
                sequence.clear();
                pending_reject.clear();
                step_groups.clear();
                feature_index = 0;
                graph_done = false;
                let mut truncated = false;
                'outer: for (k, &a) in ids.iter().enumerate() {
                    for &b in ids.iter().skip(k + 1).take(3) {
                        if candidates == h.candidates.min(279) {
                            truncated = true;
                            break 'outer;
                        }
                        candidates += 1;
                        let (i, j) = (a.min(b), a.max(b));
                        let used = rows[N..N + published].iter().any(|x| x.pair == (i, j));
                        let delta = pos[i] - pos[j];
                        if simple {
                            schedule += 16;
                            if !used {
                                sequence.push((
                                    if p == "random" {
                                        rng.draw(3)
                                    } else {
                                        delta.dot(delta).to_bits()
                                    },
                                    i,
                                    j,
                                ))
                            }
                            continue;
                        }
                        schedule += 64;
                        if rows[i].rate != rows[j].rate {
                            pending_reject.push((i, j));
                            continue;
                        }
                        let mut dist = delta.norm();
                        if p == "shared" {
                            dist = f64::INFINITY;
                            for u in members(roots[i]) {
                                for v in members(roots[j]) {
                                    schedule += 1;
                                    dist = dist.min((pos[u] - pos[v]).norm())
                                }
                            }
                        }
                        if dist > 1.2 && !matches!(p, "typed" | "detached" | "complement") {
                            continue;
                        }
                        let (a, b) = (rows[i].support(), rows[j].support());
                        let c = (a ^ b).count_ones() as f64 / (a | b).count_ones().max(1) as f64;
                        let proximity = 1. / (1. + dist);
                        let score = match p {
                            "typed" => 1.,
                            "radius" => proximity,
                            "detached" | "complement" => c,
                            _ => (c + proximity) / 2.,
                        };
                        edges.push((i, j, score, proximity));
                    }
                }
                for &(i, j) in &pending_reject {
                    require(
                        lines.next()
                            == Some(
                                format!("pair {epochs} {i} {j} 0 reject sampling alignment")
                                    .as_str(),
                            ),
                    )?;
                    rejected += 1;
                }
                if truncated {
                    require(h.stage == "candidates")?;
                    continue;
                }
                sequence.sort_unstable();
                sequence.reverse();
                if graph {
                    build += schedule - before;
                    edges.sort_unstable_by(|x, y| {
                        y.2.total_cmp(&x.2)
                            .then((labels[x.0], labels[x.1]).cmp(&(labels[y.0], labels[y.1])))
                    });
                    let record = lines.next().ok_or(BAD)?;
                    let mut expected = format!("graph {epochs} {bits}");
                    for &(a, b, _, _) in &edges {
                        write!(expected, " {a}-{b}").unwrap();
                    }
                    require(record == expected)?;
                    graph_done = true;
                }
            }
            "cluster" => {
                require(graph_done && step_groups.len() < MAX)?;
                step_groups.push((num(l, 1)?, num(l, 2)?, mask_of(l)?));
            }
            "features" => {
                let &(id, rev, bits) = step_groups.get(feature_index).ok_or(BAD)?;
                feature_index += 1;
                require(id == num(l, 1)? && rev == num(l, 2)?)?;
                let amount = bits.count_ones() as usize;
                let delta = amount * amount * N + edges.len() + amount + MAX;
                schedule += delta;
                build += delta;
                let prior = members(bits).filter(|&x| x >= N).count();
                let useful = members(bits)
                    .filter(|&x| x >= N && matches!(rows[x].leaves, 3 | 7))
                    .count();
                let mut prox = 0.;
                let mut links = 0;
                for &(i, _, _, q) in &edges {
                    if bits & (1 << i) != 0 {
                        prox += q;
                        links += 1;
                    }
                }
                require(
                    real(l, "prior_fraction")? == useful as f64 / prior.max(1) as f64
                        && real(l, "concentration")? == prox / links.max(1) as f64,
                )?;
                require(
                    n(l, "remaining")? + schedule + spectral + 256 + 496 * epochs == 1_000_000,
                )?;
            }
            "parent" => {
                schedule += MAX + edges.len();
                require(n(l, "scheduler")? == schedule && n(l, "spectral")? == spectral)?;
            }
            "open" => {
                reached |= 512;
                feature_bits = mask(super::val(l, "members")?)?;
            }
            "pair" => {
                require(!failed && epochs > 0)?;
                let (i, j) = (num(l, 2)?, num(l, 3)?);
                require(i < j && j < N + published && i != 15 && j != 15)?;
                if simple {
                    schedule += 32;
                    require(sequence.pop() == Some((part(l, 4)?.parse().map_err(|_| BAD)?, i, j)))?;
                }
                if part(l, 5)? == "reject" {
                    require(simple && rows[i].rate != rows[j].rate)?;
                    rejected += 1;
                    continue;
                }
                require(
                    rows[i].rate == rows[j].rate
                        && !rows[N..N + published].iter().any(|r| r.pair == (i, j)),
                )?;
                if p == "direct" {
                    candidates += 1;
                    require(epochs == 1 && [(0, 1), (2, 16)].get(published) == Some(&(i, j)))?;
                }
                if graph {
                    let next = edges
                        .iter()
                        .find(|&&(a, b, _, _)| {
                            (!local
                                || (feature_bits & (1 << a) != 0
                                    && rows[a].support() != rows[b].support()))
                                && !rows[N..N + published].iter().any(|r| r.pair == (a, b))
                        })
                        .ok_or(BAD)?;
                    require((i, j) == (next.0, next.1))?;
                }
                let overhead = if local {
                    95
                } else if simple {
                    0
                } else {
                    64
                };
                schedule += overhead;
                let before = spectral + schedule;
                failed = part(l, 5)? == "failed";
                let stop = if failed { h.stage } else { "success" };
                reached |= 8;
                pair_bytes = 0;
                let mut blocked = false;
                if stop != "materialization" || t.contains("budget: coefficients ") {
                    for k in [i, j] {
                        if prepared & (1 << k) == 0 {
                            if (prepared.count_ones() as usize + 1) * N > h.cap {
                                blocked = true;
                                break;
                            }
                            prepared |= 1 << k;
                            spectral += 64;
                            pair_bytes += 256;
                        }
                    }
                    if (prepared.count_ones() as usize + 1) * N > h.cap {
                        blocked = true;
                    }
                    require(blocked == (stop == "materialization"))?;
                }
                if stop != "materialization" {
                    schedule += (published + 1) * N;
                    reached |= 16;
                    if stop != "computation" {
                        reached |= 32;
                    }
                    if !matches!(stop, "computation" | "reference") {
                        reached |= 64;
                    }
                }
                if failed {
                    rejected += 1;
                    match stop {
                        "materialization" => (),
                        "reference" | "computation" => spectral += 144,
                        "publication" => {
                            let (sample, _) = spectral_sum(&rows[i], &rows[j])?;
                            let mut additional = 208;
                            for old in rows[..N + published].iter().filter(|r| r.rate != 0) {
                                additional += 1;
                                if old.data[0] == sample[0] {
                                    additional += 15;
                                    if old.data == sample {
                                        break;
                                    }
                                }
                            }
                            spectral += additional;
                        }
                        _ => return Err(BAD),
                    }
                    cost_failed = schedule + spectral - before + if local { overhead } else { 0 };
                } else {
                    let id = N + published;
                    let row = rows.get(id).ok_or(BAD)?;
                    let mut units = 208;
                    let mut shared = false;
                    for old in rows[..id].iter().filter(|r| r.rate != 0) {
                        units += 1;
                        if old.data[0] == row.data[0] {
                            units += 15;
                            if old.data == row.data {
                                shared = true;
                                break;
                            }
                        }
                    }
                    require(row.work == units)?;
                    spectral += units as usize;
                    validation_add += units as usize;
                    duplicate += usize::from(shared);
                    pair_bytes += if shared { 256 } else { 424 };
                    prepared |= 1 << id;
                    depth[id] = 1 + depth[i].max(depth[j]);
                    require(n(l, "depth")? == depth[id])?;
                    published += 1;
                    published_work += schedule + spectral - before;
                    if !simple {
                        let left = if p == "coin" {
                            rng.draw(5) & 1 == 0
                        } else {
                            labels[i] < labels[j]
                        };
                        carriers[id] = carriers[if left { i } else { j }];
                        roots[id] = roots[i] | roots[j];
                        pos[id] = (pos[i] + pos[j]) * 0.5;
                    } else {
                        carriers[id] = carriers[i];
                    }
                    for (idx, target) in [3, 7].into_iter().enumerate() {
                        if row.leaves == target && first[idx] == 0 {
                            first[idx] = schedule + spectral + 256 + 496 * epochs;
                        }
                    }
                }
                pair_cost = schedule + spectral - before + overhead;
            }
            "attempt" => {
                require(n(l, "work")? == pair_cost && n(l, "bytes")? == pair_bytes)?;
            }
            "return" => {
                unfinished += usize::from(n(l, "useful")? == 0);
            }
            "summary" => {
                schedule += 62;
                finished = true;
                require(
                    n(l, "build")? == build
                        && n(l, "retained")? == published + 15
                        && n(l, "unsuccessful")? == unfinished
                        && n(l, "first")? == first[0]
                        && n(l, "second")? == first[1],
                )?;
            }
            "spatial" => {
                let a = initial.ok_or(BAD)?;
                let b = w.stats()?;
                require(
                    l == format!(
                        "spatial {} {} {} {} drift {:?} pairs {:?}",
                        a.rg,
                        b.rg,
                        a.nearest,
                        b.nearest,
                        a.drift(b)?,
                        w.counts()
                    ),
                )?;
                reached |= 128;
                if h.stage == "verification" {
                    reached |= 256;
                }
            }
            "ledger" => {
                if h.stage == "formation" {
                    reached |= 512;
                }
                let registry = if epochs == 0 { 0 } else { 16 + 16 * epochs };
                let records = if initialized { published + 15 } else { 0 };
                let expected_validation = if initialized {
                    (3665 + 321 * published).div_ceil(8) + 2670 + 33 * records + validation_add
                } else {
                    0
                };
                let samples = if initialized {
                    (14 + published - duplicate) * 168
                } else {
                    0
                };
                require(
                    n(l, "validation")? == expected_validation
                        && n(l, "validation_bytes")?
                            == 2 * (empty + samples + 256 * records) + 3 * 640 * records,
                )?;
                if initialized {
                    spectral += 17 * (15 + published);
                }
                require(
                    l.starts_with(&format!("ledger force_diag={:?} ", w.counts()))
                        && n(l, "registry")? == registry
                        && n(l, "scheduling")? == schedule + 30000
                        && n(l, "spectral")? == spectral,
                )?;
            }
            "event" => {
                require(
                    n(l, "reached")? == reached
                        && n(l, "op")? == usize::from(failed)
                        && n(l, "published_work")? == published_work
                        && n(l, "failed")?
                            == if h.category == "Cancelled" {
                                0
                            } else {
                                cost_failed
                            }
                        && n(l, "cancelled")?
                            == if h.category == "Cancelled" {
                                cost_failed
                            } else {
                                0
                            },
                )?;
            }
            "end" => {
                let samples = if initialized {
                    (14 + published - duplicate) * 168
                } else {
                    0
                };
                let engine = w.bytes()
                    + empty
                    + samples
                    + prepared.count_ones() as usize * 256
                    + MAX * size_of::<Link>()
                    + 262144
                    + size_of::<Engine>()
                    + if finished {
                        STORAGE
                    } else {
                        QUEUE * size_of::<(u64, usize, usize)>()
                    };
                require(n(l, "engine")? == engine)?;
                require(
                    l.contains(&format!(
                        " population={} draws={:?} events=",
                        if initialized { 16 + published } else { 0 },
                        rng.draws
                    )) && n(l, "false")? == 0
                        && n(l, "candidates")? == candidates
                        && n(l, "rejected")? == rejected
                        && n(l, "bins")? == prepared.count_ones() as usize * 256,
                )?;
            }
            "root" | "graph" => return Err(BAD),
            _ => (),
        }
    }
    Ok(())
}
fn mask_of(l: &str) -> Result<u32> {
    mask(part(l, 3)?)
}
