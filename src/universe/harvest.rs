use super::*;
// Reproducible single-fault schedules for the local transaction harness.
const LATE: [&str; 6] = [
    "late-materialization",
    "late-computation",
    "late-reference",
    "late-publication",
    "late-numerical",
    "late-invalid",
];
pub struct Report {
    pub phase: Phase,
    pub event: Event,
    pub stage: Stage,
    pub reason: &'static str,
    pub m: Metrics,
    pub trace: String,
    pub bundle: Vec<u8>,
}
pub fn experiment(seed: u64, arm: &str, limits: Limits) -> Result<Report> {
    execute(seed, arm, limits, None, false)
}
pub(super) fn execute(
    seed: u64,
    arm: &str,
    limits: Limits,
    occurrence: Option<[u8; 16]>,
    historic: bool,
) -> Result<Report> {
    execute_at(seed, arm, limits, occurrence, historic, Instant::now())
}
pub(crate) fn execute_at(
    seed: u64,
    arm: &str,
    limits: Limits,
    occurrence: Option<[u8; 16]>,
    historic: bool,
    start: Instant,
) -> Result<Report> {
    let policy = collapse::policy(arm)?;
    if policy.is_none() && !ARMS.contains(&arm) {
        return Err("unknown experiment");
    }
    if limits.bytes < RESERVE {
        return Err("budget: reservation");
    }
    if [limits.stop, limits.deny]
        .into_iter()
        .flatten()
        .any(|s| !STAGES.contains(&s) && !(policy.is_some() && LATE.contains(&s)))
    {
        return Err("invalid stage");
    }
    let mut rng = Streams::new(
        seed,
        if arm.starts_with("g4-motion-") {
            "motion"
        } else {
            arm
        },
    );
    let w = World::new(&mut rng, arm, start)?;
    let mut lab = Lab::new(N, Meter::new(200_000, WALL.saturating_sub(start.elapsed())))?;
    if let Some(ns) = occurrence {
        lab.replay_namespace(ns)?
    }
    let mut context = Environment::classical(crate::kernel::Units::Normalized);
    if arm == "gravity" || arm.starts_with("g4-gravity-") {
        context.physical.gravity = Some(4.)
    }
    let env = lab.intern(context)?;
    let mut log = String::new();
    log.try_reserve_exact(256 * 1024)
        .map_err(|_| "trace allocation")?;
    writeln!(
        log,
        "{} {seed} {arm} {:032x}",
        if policy.is_some() && !historic {
            "GENESIS3"
        } else {
            "GENESIS2"
        },
        u128::from_be_bytes(lab.namespace())
    )
    .unwrap();
    writeln!(log,"environment {} catalog=1 spectral=1 streams=splitmix64v1 inventory={} population=16 dt={} softening=0.2 epochs=3",lab.canonical(env)?.hex(),if policy.is_some(){"impulses2"}else{"impulses1"},if policy.is_some(){"0.0125"}else{"0.05"}).unwrap();
    writeln!(
        log,
        "limits {} {} {} {} {}",
        limits.bytes,
        limits.candidates,
        limits.coefficients,
        limits.stop.unwrap_or("none"),
        limits.deny.unwrap_or("none")
    )
    .unwrap();
    lab.progress.stop = limits.stop;
    lab.progress.deny = limits.deny;
    let mut e = Engine {
        lab,
        w,
        env,
        budget: knowledge::Budget::new(20_000, WALL.saturating_sub(start.elapsed())),
        links: buffer(MAX)?,
        rng,
        seen: [[false; MAX]; MAX],
        m: Metrics::default(),
        limits,
        start,
        phase: Phase::Initialized,
        log,
    };
    let mut outcome = e.run(arm);
    let last = e.links.iter().rev().find_map(|s| s.payload);
    if e.lab.count() != e.links.iter().filter(|s| s.payload.is_some()).count() {
        return Err("partial publication");
    }
    // A bounded audit copy is mandatory even on interrupted normal export.
    if outcome.is_ok() {
        outcome = outcome.and_then(|r| e.lab.progress.enter(Stage::Harvest).map(|_| r))
    }
    let bundle = match last {
        Some(h) => e.lab.export_bytes(h)?,
        None => Vec::new(),
    };
    if outcome.is_ok() {
        outcome = outcome.and_then(|r| e.lab.progress.enter(Stage::Verification).map(|_| r))
    }
    if e.log.starts_with("GENESIS3 ") {
        e.charge(30_000)?;
    }
    let mut verifier = Lab::new(N, Meter::new(200_000, WALL.saturating_sub(start.elapsed())))?;
    if let Some(last) = last {
        let h = verifier.import_bytes(&bundle, &bundle, &["impulse"], || false)?;
        if verifier.get(h)?.evidence() != e.lab.get(last)?.evidence() {
            return Err("harvest ancestry");
        }
    }
    let reason = outcome.unwrap_or_else(|err| err);
    let event = Event::classify(reason);
    e.phase.transition(event.phase())?;
    e.m.reference = e.lab.progress.terms;
    e.track()?;
    let validation_bytes = verifier.bytes() * 2 + bundle.capacity() * 3;
    if validation_bytes > RESERVE / 2 {
        return Err("budget: validation");
    }
    writeln!(e.log,"ledger force_diag={:?} spectral={} registry={} validation={} validation_bytes={} reservation={} scheduling={}",e.w.counts(),e.lab.costs().work,20_000-e.budget.remaining(),verifier.costs().work,validation_bytes,RESERVE,e.m.work).unwrap();
    e.m.work = e.work() + verifier.costs().work;
    e.check()?;
    e.m.completed =
        e.m.work
            .checked_sub(e.m.failed + e.m.cancelled)
            .ok_or("accounting")?;
    e.m.attempted = e.m.work;
    let m = &e.m;
    let p = &e.lab.progress;
    let last_id = e.links.last().map_or(0, |s| s.id + 1);
    writeln!(e.log,"event {event:?} stage={} reached={} observed={} op={} last={} attempted={} completed={} failed={} cancelled={} published_work={} released={} unused={} replay_terms={}",p.stage.label(),p.reached,p.observed,p.operation,last_id,m.work,m.completed,m.failed,m.cancelled,m.published_work,RESERVE,1_000_000-m.work,verifier.progress.terms).unwrap();
    writeln!(e.log,"end {:?} {reason} population={} draws={:?} events={} hits={} false={} missed={} work={} candidates={} rejected={} reference={} engine={} bins={} replay=cosmos.run.{seed}.{arm}",e.phase,e.links.len(),e.rng.draws,m.events,m.hits,m.false_matches,usize::from(m.hits==0),m.work,m.candidates,m.rejected,m.reference,m.engine,m.peak_bins).unwrap();
    invariants(&e.log, &bundle)?;
    for link in &e.links {
        if let Some(h) = link.payload {
            e.lab.evict(h)?
        }
    }
    e.m.elapsed_ns = start.elapsed().as_nanos();
    Ok(Report {
        phase: e.phase,
        event,
        stage: e.lab.progress.stage,
        reason,
        m: e.m,
        trace: e.log,
        bundle,
    })
}
/// Reconstruct every supported root/arm with the same occurrence. All
/// deterministic references and measurements must agree, including the binary DAG.
pub fn verify(trace: &str, bundle: &[u8]) -> Result<()> {
    if trace.len() > 256 * 1024 || bundle.len() > 32768 {
        return Err("oversized harvest");
    }
    let mut header = trace.lines().next().ok_or("header")?.split_whitespace();
    let schema = header.next();
    let legacy = schema == Some("GENESIS1");
    if !legacy && schema != Some("GENESIS2") && schema != Some("GENESIS3") {
        return Err("schema");
    }
    let seed = header.next().ok_or("root")?.parse().map_err(|_| "seed")?;
    let arm = header.next().ok_or("arm")?;
    let ns = u128::from_str_radix(header.next().ok_or("namespace")?, 16)
        .map_err(|_| "namespace")?
        .to_be_bytes();
    let mut args = trace
        .lines()
        .nth(2)
        .ok_or("limits")?
        .split_whitespace()
        .skip(1);
    let mut next = || {
        args.next()
            .ok_or("limits")?
            .parse::<usize>()
            .map_err(|_| "limit value")
    };
    let limits = Limits {
        bytes: next()?,
        candidates: next()?,
        coefficients: next()?,
        stop: stage_arg(args.next())?,
        deny: if legacy {
            None
        } else {
            stage_arg(args.next())?
        },
    };
    if legacy {
        if !trace
            .lines()
            .last()
            .is_some_and(|l| l.starts_with("end Completed "))
            || limits.stop.is_some()
        {
            return Err("legacy incomplete or inconsistent event");
        }
    } else {
        invariants(trace, bundle)?;
    }
    let result = execute(seed, arm, limits, Some(ns), schema != Some("GENESIS3"))?;
    if legacy {
        // Frozen ARM64 v1 model excludes the 96 bytes of added lifecycle metadata.
        let mut projection = String::new();
        for line in result.trace.lines() {
            if line.starts_with("event ") {
                continue;
            }
            if line.starts_with("GENESIS2") {
                writeln!(projection, "{}", line.replacen("GENESIS2", "GENESIS1", 1)).unwrap()
            } else if line.starts_with("limits ") {
                writeln!(
                    projection,
                    "{}",
                    line.strip_suffix(" none").ok_or("legacy limits")?
                )
                .unwrap()
            } else if line.starts_with("end ") {
                writeln!(
                    projection,
                    "{}",
                    line.replace(
                        &format!("engine={}", result.m.engine),
                        &format!(
                            "engine={}",
                            result.m.engine.checked_sub(96).ok_or("layout")?
                        )
                    )
                )
                .unwrap()
            } else {
                writeln!(projection, "{line}").unwrap()
            }
        }
        if projection != trace || result.bundle != bundle {
            return Err("legacy mismatch");
        }
        return Ok(());
    }
    if result.trace != trace || result.bundle != bundle {
        return Err("manifest or lineage mismatch");
    }
    Ok(())
}
pub(super) fn stage_arg(s: Option<&str>) -> Result<Option<&'static str>> {
    match s {
        Some("none") => Ok(None),
        Some(x) => STAGES
            .iter()
            .chain(LATE.iter())
            .copied()
            .find(|a| *a == x)
            .map(Some)
            .ok_or("unknown stage"),
        None => Err("missing stage"),
    }
}
fn field<'a>(line: &'a str, key: &str) -> Result<&'a str> {
    line.split_whitespace()
        .find_map(|w| w.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v))
        .ok_or("missing field")
}
fn number(line: &str, key: &str) -> Result<usize> {
    field(line, key)?
        .parse()
        .ok()
        .filter(|&x| x <= crate::kernel::MAX_BYTES)
        .ok_or("invalid counter")
}
/// Independent trace grammar and conservation constraints, before calling replay.
pub fn invariants(t: &str, bundle: &[u8]) -> Result<()> {
    if t.len() > 262144 || bundle.len() > 32768 {
        return Err("record size");
    }
    let line = |prefix: &str| {
        let mut a = t.lines().filter(|l| l.starts_with(prefix));
        let x = a.next().ok_or("missing record")?;
        if a.next().is_some() {
            return Err("duplicate record");
        }
        Ok(x)
    };
    let end = line("end ")?;
    if number(line("environment ")?, "population")? != N {
        return Err("initial inventory");
    }
    let ev = line("event ")?;
    let ledger = line("ledger ")?;
    let limits = line("limits ")?;
    let limit = |i| limits.split_whitespace().nth(i).ok_or("limit");
    let stage = field(ev, "stage")?;
    let ix = STAGES.iter().position(|&x| x == stage).ok_or("stage")?;
    let reached = number(ev, "reached")?;
    if reached & (1 << ix) == 0 || reached >= 1024 {
        return Err("unreached stage");
    }
    let category = ev.split_whitespace().nth(1).ok_or("event")?;
    let observed = field(ev, "observed")?;
    let roots = t.lines().filter(|s| s.starts_with("root ")).count();
    let published = t
        .lines()
        .filter(|s| s.starts_with("pair ") && s.contains(" derive "))
        .count();
    let pop = roots + published;
    let coeff = limit(3)?.parse::<usize>().map_err(|_| "quota")?;
    let bins = number(end, "bins")? / 16;
    let candidates = number(end, "candidates")?;
    let scheduled =
        |x: &str| x == stage || (published > 0 && x.strip_prefix("late-") == Some(stage));
    let valid = match category {
        "Cancelled" => {
            end.starts_with("end Cancelled cancelled ")
                && observed == "true"
                && scheduled(limit(4)?)
                && !scheduled(limit(5)?)
        }
        "Exhausted" => {
            end.starts_with("end Exhausted budget: ")
                && match end.split_whitespace().nth(3) {
                    Some("stage") => scheduled(limit(5)?),
                    Some("coefficients") => {
                        matches!(stage, "initialization" | "materialization") && bins + N > coeff
                    }
                    Some("candidates") => {
                        stage == "candidates" && candidates.to_string() == limit(2)?
                    }
                    _ => false,
                }
        }
        "NoEligible" => {
            end.starts_with("end Completed no-eligible ")
                && published == 0
                && stage == "verification"
        }
        "EpochLimit" => {
            end.starts_with("end Completed epoch-limit ")
                && stage == "verification"
                && t.lines().filter(|l| l.starts_with("step ")).count() == N * EPOCHS
        }
        "Invalid" => end.starts_with("end Failed invalid"),
        "Numerical" => end.starts_with("end Failed numerical"),
        "Internal" => end.starts_with("end Failed ") && !end.contains("budget:"),
        _ => false,
    };
    if !valid || (category != "Cancelled" && observed != "false") {
        return Err("termination mismatch");
    }
    if reached & 1 == 0
        || (ix > 0 && roots != N)
        || (ix >= 2 && !t.lines().any(|s| s.starts_with("step ")))
        || (matches!(ix, 3..=6) && !t.lines().any(|s| s.contains(" failed ")))
        || (matches!(ix, 7 | 8) && !t.lines().any(|s| s.starts_with("spatial ")))
    {
        return Err("stage evidence");
    }
    let datasets = if bundle.is_empty() {
        0
    } else {
        *bundle.get(4).ok_or("bundle")? as usize
    };
    if roots > N
        || published > EVENTS
        || pop != number(end, "population")?
        || pop != number(ev, "last")?
        || published != number(end, "events")?
        || datasets != roots.min(N - 1) + published
        || bins > coeff
    {
        return Err("publication mismatch");
    }
    if t.starts_with("GENESIS3 ") {
        collapse::audit(t, bundle)?;
    } else if line("GENESIS2 ")?
        .split_whitespace()
        .nth(2)
        .is_some_and(|s| s.starts_with("g4-"))
    {
        collapse::legacy_audit(t)?;
    }
    let mut terms = 0;
    let mut committed = 0;
    for l in t.lines().filter(|s| s.starts_with("pair ")) {
        let cost = if l.contains(" Multiply ") { N * N } else { N };
        if l.contains(" derive ") {
            terms += cost;
            committed += cost
        }
        if l.contains(" failed ") && matches!(stage, "computation" | "reference" | "publication") {
            terms += cost
        }
    }
    let pairs = ledger
        .split_once('(')
        .and_then(|(_, s)| s.split_once(')'))
        .and_then(|(s, _)| s.split_once(", "))
        .ok_or("pairs")?;
    let pair = |s: &str| {
        s.parse::<usize>()
            .ok()
            .filter(|&v| v <= 2000)
            .ok_or("pair count")
    };
    let total = pair(pairs.0)?
        + pair(pairs.1)?
        + number(ledger, "spectral")?
        + number(ledger, "registry")?
        + number(ledger, "validation")?
        + number(ledger, "scheduling")?;
    if total != number(end, "work")?
        || total != number(ev, "attempted")?
        || total != number(ev, "completed")? + number(ev, "failed")? + number(ev, "cancelled")?
        || number(ev, "published_work")? > number(ev, "completed")?
        || total + number(ev, "unused")? != 1_000_000
        || number(ev, "released")? != RESERVE
        || number(ledger, "reservation")? != RESERVE
        || terms != number(end, "reference")?
        || committed != number(ev, "replay_terms")?
    {
        return Err("ledger mismatch");
    }
    Ok(())
}
