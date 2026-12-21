//! Fixed two-level inheritance experiment. Live capabilities never cross the wire.
use super::*;
use crate::{kernel::Units::Normalized, knowledge::*};
use std::time::Duration;
mod audit;
pub(crate) mod capture;
pub use audit::verify_family;
pub const CASES: [&str; 7] = [
    "energy",
    "density",
    "changed",
    "alternate",
    "strong",
    "flat",
    "speed",
];
pub const ARMS6: [&str; 7] = [
    "cold",
    "indexed",
    "cache",
    "child",
    "merge",
    "starts",
    "independent",
];
pub const ROOT: &str = "g4-base-detached";
const SLICE: usize = 10000;
const TOTAL: usize = 1_000_000;
const BAD: &str = "family integrity";
fn ensure(ok: bool) -> Result<()> {
    ok.then_some(()).ok_or(BAD)
}
fn remaining(start: Instant) -> Result<Duration> {
    WALL.checked_sub(start.elapsed()).ok_or("family deadline")
}
fn base() -> Environment {
    Environment::classical(Normalized)
}
#[derive(Clone, Copy)]
struct Ticket {
    owner: EnvId,
    index: usize,
    revision: u8,
}
#[derive(Clone, Copy, Default)]
struct Node {
    depth: u8,
    children: u8,
}
struct Tree {
    owner: EnvId,
    nodes: [Node; 5],
    len: usize,
}
impl Tree {
    fn new(owner: EnvId) -> Self {
        Self {
            owner,
            nodes: [Node::default(); 5],
            len: 0,
        }
    }
    fn check(&self, t: Ticket) -> Result<usize> {
        ensure(t.owner == self.owner && t.revision == 1 && t.index < self.len)?;
        Ok(t.index)
    }
    fn insert(&mut self, parents: &[Ticket]) -> Result<Ticket> {
        ensure(self.len < 5 && parents.len() <= 2 && parents.is_empty() == (self.len == 0))?;
        let mut depth = 0;
        let mut seen = 0;
        for &p in parents {
            let i = self.check(p)?;
            ensure(seen & (1 << i) == 0 && self.nodes[i].children < 2)?;
            seen |= 1 << i;
            depth = depth.max(self.nodes[i].depth + 1);
        }
        ensure(depth <= 2)?;
        for p in parents {
            self.nodes[p.index].children += 1
        }
        let index = self.len;
        self.nodes[index].depth = depth;
        self.len += 1;
        Ok(Ticket {
            owner: self.owner,
            index,
            revision: 1,
        })
    }
}
struct Ledger {
    used: usize,
    held: usize,
    start: Instant,
}
impl Ledger {
    fn begin(&mut self, n: usize) -> Result<()> {
        remaining(self.start)?;
        ensure(n > 0 && self.held == 0 && n <= TOTAL.checked_sub(self.used).ok_or(BAD)?)?;
        self.held = n;
        Ok(())
    }
    fn end(&mut self, n: usize) -> Result<usize> {
        ensure(self.held > 0 && n <= self.held)?;
        let refund = self.held - n;
        self.used = self.used.checked_add(n).ok_or(BAD)?;
        self.held = 0;
        Ok(refund)
    }
    fn job<T>(&mut self, limit: usize, action: impl FnOnce(&mut Budget) -> Result<T>) -> Result<T> {
        self.begin(limit)?;
        let mut budget = Budget::new(limit, WALL.saturating_sub(self.start.elapsed()));
        let result = action(&mut budget);
        self.end(limit - budget.remaining())?;
        remaining(self.start)?;
        result
    }
}
#[derive(Clone, Copy)]
pub struct Problem {
    pub env: Environment,
    pub input: State,
    pub target: Field,
}
pub fn problem(case: &str, draw: u64) -> Result<Problem> {
    use Field::*;
    ensure(CASES.contains(&case))?;
    let mut env = base();
    let mut input = State::new(0, Normalized);
    let m = 1. + (draw % 31) as f64;
    let x = 1. + ((draw >> 8) % 13) as f64;
    input.put(Mass, Value::Scalar(m))?;
    let target = match case {
        "density" | "flat" => {
            if case == "flat" {
                env.physical.sphere = Some(false)
            }
            input.put(Radius, Value::Scalar(x))?;
            Density
        }
        "alternate" => {
            input.put(Momentum, Value::Vector(V(3. * x * m, 4. * x * m, 0.)))?;
            Energy
        }
        _ => {
            if case == "strong" {
                env.physical.model = Some(Model::StrongField)
            }
            if case == "changed" {
                env.numerical.tolerance = 1e-11
            }
            input.put(Velocity, Value::Vector(V(3. * x, 4. * x, 0.)))?;
            if case == "speed" { Speed } else { Energy }
        }
    };
    Ok(Problem { env, input, target })
}
pub fn branch(seed: u64, i: usize) -> Result<u64> {
    ensure(i < 2)?;
    Ok(Streams::new(seed, "family").draw(4 + i))
}
#[derive(Clone, Copy)]
struct Source {
    origin: Ticket,
    plan: Plan,
    context: Portable,
    version: u8,
    observation: Value,
}
#[derive(Clone, Copy)]
struct Bundle {
    plans: [Option<Plan>; 2],
    parents: [Ticket; 2],
    negative: Decision,
}
const PATHS: [&[Key]; 2] = [&[Key(6, 1)], &[Key(1, 1), Key(2, 1)]];
pub fn restore_training(index: usize, path: &[Key], env: Portable) -> Result<Plan> {
    ensure(PATHS.get(index) == Some(&path) && env == base().encode()?)?;
    let x = problem(CASES[index], 0)?;
    Plan::restore(env, &x.input, x.target, path)
}
fn train(index: usize, origin: Ticket, b: &mut Budget) -> Result<Source> {
    let mut reg = Registry::new()?;
    let x = problem(CASES[index], 0)?;
    let id = reg.intern(x.env)?;
    let p = reg.search(&x.input, id, x.target, Search::Backward, b)?;
    let plan = *p.plans.first().ok_or(BAD)?;
    let observation = plan.run(&reg, id, &x.input, b)?;
    Ok(Source {
        origin,
        plan,
        context: reg.export(id)?,
        version: 1,
        observation,
    })
}
fn reconcile(tree: &Tree, sources: [Source; 2], b: &mut Budget, interrupt: bool) -> Result<Bundle> {
    let mut plans = [None; 2];
    let mut reg = Registry::new()?;
    for (i, s) in sources.iter().enumerate() {
        b.charge(32)?;
        if tree.check(s.origin)? != i + 1 {
            return Err("missing ordered provenance");
        }
        if s.version != 1 {
            return Err("catalog conflict");
        }
        if s.context != base().encode()? {
            return Err("environment disagreement");
        }
        let x = problem(CASES[i], 0)?;
        let id = reg.import(s.context, s.context.bytes())?;
        let plan = restore_training(i, s.plan.steps(), s.context)?;
        if plan != s.plan {
            return Err("contradictory prerequisites");
        }
        if plan.run(&reg, id, &x.input, b)? != s.observation {
            return Err("numerical disagreement");
        }
        plans[i] = Some(plan)
    }
    let bad = problem("strong", 0)?;
    let denied = reg.intern(bad.env)?;
    let negative = reg.applicability(Key(6, 1), &bad.input, denied)?;
    ensure(negative == Decision::Unsupported)?;
    if interrupt {
        b.cancel()
    }
    b.charge(8)?;
    Ok(Bundle {
        plans,
        parents: sources.map(|s| s.origin),
        negative,
    })
}
pub struct Answer {
    pub path: String,
    pub value: Option<f64>,
    pub strategy: &'static str,
    pub invalid: bool,
    pub lookup: u128,
    pub attempt: u128,
    pub execution: u128,
    pub first: usize,
    pub peak: usize,
}
pub fn solve(
    x: Problem,
    arm: &str,
    plans: [Option<Plan>; 2],
    draw: u64,
    b: &mut Budget,
) -> Result<Answer> {
    ensure(ARMS6.contains(&arm))?;
    let initial = b.remaining();
    let mut reg = Registry::new()?;
    let id = reg.intern(x.env)?;
    let mut a = Answer {
        path: String::new(),
        value: None,
        strategy: "backward",
        invalid: false,
        lookup: 0,
        attempt: 0,
        execution: 0,
        first: 0,
        peak: reg.bytes(),
    };
    let t = Instant::now();
    b.charge(8)?;
    let p = match x.target {
        Field::Energy => plans[0],
        Field::Density => plans[1],
        _ => None,
    };
    a.lookup = t.elapsed().as_nanos();
    let value = |v| match v {
        Value::Scalar(y) => Ok(y),
        _ => Err(BAD),
    };
    if let Some(plan) = p {
        ensure(plan.steps() == PATHS[usize::from(x.target == Field::Density)])?;
        let t = Instant::now();
        let tried = plan.run(&reg, id, &x.input, b);
        a.attempt = t.elapsed().as_nanos();
        match tried {
            Ok(v) => {
                a.strategy = "reuse";
                a.value = Some(value(v)?);
                a.path = keys(plan);
                a.first = initial - b.remaining();
                return Ok(a);
            }
            Err("binding mismatch") => a.invalid = true,
            Err(e) => return Err(e),
        }
    }
    let t = Instant::now();
    let methods: &[_] = match arm {
        "cold" => {
            a.strategy = "scan";
            &[Search::Scan]
        }
        "indexed" => {
            a.strategy = "index";
            &[Search::Indexed]
        }
        "starts" if draw & 1 == 1 => {
            a.strategy = "scan-index";
            &[Search::Scan, Search::Indexed]
        }
        "starts" => {
            a.strategy = "index-scan";
            &[Search::Indexed, Search::Scan]
        }
        "independent" => {
            a.strategy = "two";
            &[Search::Backward, Search::Indexed]
        }
        _ => &[Search::Backward],
    };
    for (round, method) in methods.iter().enumerate() {
        let offset = if arm == "starts" {
            (draw as usize % 11 + round * 5) % 11
        } else {
            0
        };
        let q = reg.search_from(&x.input, id, x.target, *method, b, offset)?;
        a.peak = a.peak.max(q.peak_bytes + reg.bytes());
        ensure(!q.conflict && !q.truncated)?;
        if let Some(p) = q.plans.first() {
            let v = value(p.run(&reg, id, &x.input, b)?)?;
            if let Some(old) = a.value {
                ensure(old == v)?
            } else {
                a.first = initial - b.remaining();
                a.value = Some(v);
                a.path = keys(*p)
            }
        } else {
            ensure(matches!(
                q.verdict,
                SearchVerdict::Context(Decision::Inapplicable | Decision::Unsupported)
            ))?;
            a.path = "denied".to_owned()
        }
    }
    a.execution = t.elapsed().as_nanos();
    Ok(a)
}
fn keys(p: Plan) -> String {
    let mut s = String::new();
    for k in p.steps() {
        write!(s, "{}v{}.", k.0, k.1).unwrap()
    }
    s
}

#[derive(Default)]
pub struct Times {
    pub root: u128,
    pub build: u128,
    pub lookup: u128,
    pub attempt: u128,
    pub execution: u128,
    pub verify: u128,
    pub total: u128,
    pub peak: usize,
}
pub struct Trial {
    pub record: String,
    pub times: Times,
}
fn spectral_goal(draw: u64) -> [f64; N] {
    let i = draw as usize % 13;
    let j = (i + 1 + (draw >> 16) as usize % 12) % 13;
    let mut target = [0.; N];
    for k in [i, j] {
        target[k.min(11)] += 1.
    }
    target
}
fn receipt(seed: u64, case: &str, arm: &str, ns: Option<[u8; 16]>) -> Result<Trial> {
    receipt_at(seed, case, arm, ns, Instant::now())
}
fn receipt_at(
    seed: u64,
    case: &str,
    arm: &str,
    ns: Option<[u8; 16]>,
    start: Instant,
) -> Result<Trial> {
    ensure(CASES.contains(&case) && ARMS6.contains(&arm))?;
    let root = harvest::execute_at(seed, ROOT, Limits::default(), ns, false, start)?;
    ensure(root.phase == Phase::Completed && root.m.events > 0 && root.m.work <= 921800)?;
    let mut times = Times {
        root: start.elapsed().as_nanos(),
        peak: root.m.engine,
        ..Times::default()
    };
    let namespace = root.trace.split_whitespace().nth(3).ok_or(BAD)?;
    let mut ledger = Ledger {
        used: root.m.work,
        held: 0,
        start,
    };
    let t = Instant::now();
    let mut reg = Registry::new()?;
    let mut tree = Tree::new(reg.intern(base())?);
    let origin = tree.insert(&[])?;
    let mut plans = [None; 2];
    let mut parents = [origin; 2];
    let kind = match arm {
        "merge" => "1+2",
        "child" => "1",
        "cache" => "flat",
        _ => "root",
    };
    if matches!(arm, "cache" | "child" | "merge") {
        let n = if arm == "child" { 1 } else { 2 };
        let mut sources = buffer(2)?;
        for i in 0..n {
            let parent = if arm == "cache" {
                origin
            } else {
                tree.insert(&[origin])?
            };
            let s = ledger.job(SLICE, |b| train(i, parent, b))?;
            sources.push(s);
            parents[i] = parent;
            plans[i] = Some(s.plan);
        }
        if arm == "merge" {
            let merged = ledger.job(SLICE, |b| {
                reconcile(&tree, [sources[0], sources[1]], b, false)
            })?;
            ensure(merged.negative == Decision::Unsupported)?;
            plans = merged.plans;
            parents = merged.parents;
        }
    }
    ledger.begin(256)?;
    ledger.end(256)?;
    times.build = t.elapsed().as_nanos();
    let build = ledger.used - root.m.work;
    let mut record = format!(
        "G6v1 {namespace} {seed} {case} {arm} eq1.add1.sm1 {} {build} {kind} impulses2 {}\n",
        root.m.work,
        if arm == "merge" {
            "strong6:unsupported"
        } else {
            "-"
        }
    );
    let mut returned = 0;
    for i in 0..2 {
        let links = if arm == "merge" {
            &parents[..]
        } else {
            &parents[..1]
        };
        let id = tree.insert(links)?;
        let draw = branch(seed, i)?;
        let x = problem(case, draw)?;
        let before = ledger.used;
        let answer = ledger.job(SLICE, |b| {
            let a = solve(x, arm, plans, draw, b)?;
            b.charge(4096)?;
            Ok(a)
        })?;
        let hit =
            collapse::score(&root.trace, &root.bundle, &spectral_goal(draw))?.map_or(0, |p| p.0);
        let cost = ledger.used - before;
        returned += SLICE - cost;
        times.lookup += answer.lookup;
        times.attempt += answer.attempt;
        times.execution += answer.execution;
        ensure(answer.peak < 1 << 20)?;
        let result = answer
            .value
            .map_or("-".to_owned(), |v| format!("{:016x}", v.to_bits()));
        writeln!(
            record,
            "D {} {draw} {} {} {} {} {result} {cost} {} {} {hit}",
            id.index,
            x.env.encode()?.hex(),
            answer.strategy,
            u8::from(answer.invalid),
            answer.path,
            answer.first,
            answer.peak
        )
        .unwrap();
    }
    let total = ledger.used;
    writeln!(record, "End {total} {} {returned}", TOTAL - total).unwrap();
    remaining(start)?;
    times.total = start.elapsed().as_nanos();
    Ok(Trial { record, times })
}
pub fn trial(seed: u64, case: &str, arm: &str) -> Result<Trial> {
    let mut tr = receipt(seed, case, arm, None)?;
    let t = Instant::now();
    verify_family(&tr.record)?;
    tr.times.verify = t.elapsed().as_nanos();
    Ok(tr)
}

/// Condition on the same independently checked candidate ordering and physical history.
pub fn ablate(seed: u64, policy: &str) -> Result<String> {
    let start = Instant::now();
    let root = experiment(seed, ROOT, Limits::default())?;
    let mut pairs = buffer(3)?;
    let mut local = 0usize;
    for row in root.trace.lines() {
        let v = |i| {
            row.split_whitespace()
                .nth(i)
                .ok_or(BAD)?
                .parse::<usize>()
                .map_err(|_| BAD)
        };
        if row.starts_with("pair ") && row.contains(" derive ") && pairs.len() < 3 {
            let (a, b) = (v(2)?, v(3)?);
            ensure(a < b && b < 13)?;
            pairs.push((a, b));
        }
        if row.starts_with("return ") {
            local += number(row, "spent=")?
        }
    }
    ensure(pairs.len() == 3 && root.m.work <= 921800)?;
    let common = start.elapsed().as_nanos();
    let graph = number(
        root.trace
            .lines()
            .find(|s| s.starts_with("summary "))
            .ok_or(BAD)?,
        "build=",
    )?;
    let mut lab = Lab::new(N, Meter::new(12288, remaining(start)?))?;
    let env = lab.intern(base())?;
    let mut handles = buffer(13)?;
    for i in 0..13 {
        let mut sample = [0.; N];
        sample[i.min(11)] = 1.;
        handles.push(lab.insert(
            Dataset(i as u64, 1),
            env,
            Metadata::pattern(),
            &sample,
            "impulse",
        )?)
    }
    let goal = spectral_goal(branch(seed, 0)?);
    let mut setup = 0;
    let mut audit_ns = 0;
    let mut execution = 0;
    let mut hit = false;
    let base_bytes = lab.bytes();
    let mut checked = 0;
    for (k, &(i, j)) in pairs.iter().enumerate() {
        let t = Instant::now();
        let (x, y) = match policy {
            "index" => (handles[i], handles[j]),
            "ordinary" | "quota" => {
                let find = |i: usize| {
                    handles
                        .iter()
                        .copied()
                        .find(|&h| lab.get(h).is_ok_and(|s| s.key() == Dataset(i as u64, 1)))
                        .ok_or(BAD)
                };
                (find(i)?, find(j)?)
            }
            _ => return Err(BAD),
        };
        let cap = base_bytes + 32768;
        let held = if policy == "quota" {
            Some(lab.meter.restrict(4096)?)
        } else {
            None
        };
        setup += t.elapsed().as_nanos();
        let t = Instant::now();
        let answer = lab.interact_capped(
            1 + k as u64,
            Dataset(16 + k as u64, 1),
            x,
            y,
            Operation::Add,
            cap,
        );
        if let Some(old) = held {
            lab.meter.restore(old)
        }
        let out = answer?;
        execution += t.elapsed().as_nanos();
        let t = Instant::now();
        let sample = lab.get(out)?.samples();
        for (p, &v) in sample.iter().enumerate() {
            ensure((v - f64::from(p == i.min(11)) - f64::from(p == j.min(11))).abs() <= 1e-10)?;
            checked += 1;
        }
        hit |= sample.iter().zip(goal).all(|(a, b)| (a - b).abs() <= 1e-10);
        audit_ns += t.elapsed().as_nanos();
    }
    remaining(start)?;
    let work = root.m.work + lab.costs().work + 4096;
    ensure(work <= TOTAL && lab.bytes() < 1 << 20)?;
    Ok(format!(
        "{seed},{policy},{graph},{local},{common},{setup},{execution},{audit_ns},{checked},{hit},{work},{}",
        start.elapsed().as_nanos()
    ))
}
fn number(line: &str, prefix: &str) -> Result<usize> {
    line.split_whitespace()
        .find_map(|x| x.strip_prefix(prefix))
        .ok_or(BAD)?
        .parse()
        .map_err(|_| BAD)
}

/// Read-only projections from a verified merger. Data and physical state are
/// references to the one verified root, never copied into planner bindings.
#[derive(Default)]
pub struct Select {
    pub laws: bool,
    pub inventory: bool,
    pub plans: [bool; 2],
    pub observations: bool,
    pub negatives: bool,
    pub counterexamples: bool,
    pub hypotheses: bool,
    pub physical: bool,
}
pub struct Projection<'a> {
    pub namespace: &'a str,
    pub laws: Option<&'static [Equation]>,
    pub inventory: Option<&'static str>,
    pub plans: [Option<Plan>; 2],
    pub responses: [Option<&'a str>; 2],
    pub negative: Option<(Portable, Key, Decision)>,
    pub counterexample: Option<&'a str>,
    pub hypothesis: Option<&'static str>,
    pub physical_root: Option<(u64, &'static str, usize)>,
}
pub fn project(text: &str, select: Select) -> Result<Projection<'_>> {
    verify_family(text)?;
    let (seed, _, arm, _) = audit::independent(text)?;
    ensure(arm == "merge")?;
    let mut rows = text.lines();
    let namespace = rows
        .next()
        .and_then(|s| s.split_whitespace().nth(1))
        .ok_or(BAD)?;
    let observed = [rows.next(), rows.next()];
    let mut plans = [None; 2];
    for (i, wanted) in select.plans.into_iter().enumerate() {
        if wanted {
            plans[i] = Some(restore_training(i, PATHS[i], base().encode()?)?)
        }
    }
    let counterexample = observed
        .iter()
        .flatten()
        .find(|s| s.split_whitespace().nth(5) == Some("1"))
        .copied();
    Ok(Projection {
        namespace,
        laws: select.laws.then_some(&RULES),
        inventory: select.inventory.then_some("impulses2"),
        plans,
        responses: if select.observations {
            observed
        } else {
            [None; 2]
        },
        negative: select.negatives.then_some((
            problem("strong", 0)?.env.encode()?,
            Key(6, 1),
            Decision::Unsupported,
        )),
        counterexample: if select.counterexamples {
            counterexample
        } else {
            None
        },
        hypothesis: select
            .hypotheses
            .then_some("RQ-003: transfer may reduce unseen task cost"),
        physical_root: select.physical.then_some((seed, ROOT, 0)),
    })
}

pub(crate) fn scheduled_verify(text: &str, start: Instant) -> Result<usize> {
    let (s, c, a, n) = audit::independent(text)?;
    ensure(receipt_at(s, c, a, Some(n), start)?.record == text)?;
    text.lines()
        .last()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|n| n.parse().ok())
        .ok_or(BAD)
}

#[cfg(test)]
mod tests;
