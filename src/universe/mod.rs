//! One bounded experiment. Physical transactions precede an immutable encounter snapshot.
use crate::{
    Result, buffer,
    kernel::WALL,
    knowledge::{self, EnvId, Environment},
    math::V,
    spectral::{Dataset, Handle, Lab, Metadata, Meter, Operation},
};
use std::{fmt::Write, time::Instant};
mod collapse;
mod harvest;
mod lifecycle;
pub use lifecycle::*;
mod streams;
mod world;
pub use harvest::*;
use streams::Streams;
use world::World;
const N: usize = 16;
const EPOCHS: usize = 3;
const EVENTS: usize = 15;
const MAX: usize = N + EVENTS;
const QUEUE: usize = 3 * MAX;
const RESERVE: usize = 8 << 20;
pub const ARMS: [&str; 12] = [
    "base",
    "repeat",
    "placement",
    "motion",
    "random",
    "order",
    "gravity",
    "stochastic",
    "combined",
    "inertial",
    "disabled",
    "eager",
];
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Initialized,
    Active,
    Completed,
    Exhausted,
    Cancelled,
    Failed,
}
#[derive(Clone, Copy)]
pub struct Limits {
    pub bytes: usize,
    pub candidates: usize,
    pub coefficients: usize,
    pub deny: Option<&'static str>,
    pub stop: Option<&'static str>,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            bytes: RESERVE,
            candidates: QUEUE * EPOCHS,
            coefficients: MAX * N,
            stop: None,
            deny: None,
        }
    }
}
#[derive(Clone, Copy)]
struct Link {
    id: usize,
    revision: usize,
    physical: Option<usize>,
    fields: Option<knowledge::State>,
    payload: Option<Handle>,
    env: EnvId,
    anchor: usize,
    depth: usize,
}
impl Link {
    fn validate(self, lab: &Lab, w: &World, rev: usize) -> Result<()> {
        lab.canonical(self.env)?;
        if self.revision != rev {
            return Err("stale object");
        }
        w.object(self.anchor)?;
        if let Some(p) = self.physical {
            if w.object(p)?.id != self.id as u64
                || self.fields.is_none_or(|s| s.object() != self.id as u64)
            {
                return Err("physical association");
            }
        } else if self.fields.is_some() || self.depth == 0 {
            return Err("missing carrier");
        }
        if let Some(h) = self.payload {
            let s = lab.get(h)?;
            if s.key() != Dataset(self.id as u64, 1)
                || s.representation().content.environment != lab.canonical(self.env)?
            {
                return Err("dataset association");
            }
        }
        Ok(())
    }
}
#[derive(Default, Debug)]
pub struct Metrics {
    pub candidates: usize,
    pub encounters: usize,
    pub eligible: usize,
    pub rejected: usize,
    pub events: usize,
    pub duplicates: usize,
    pub depth: usize,
    pub unique: usize,
    pub hits: usize,
    pub false_matches: usize,
    pub first_work: usize,
    pub prepared: usize,
    pub reused: usize,
    pub peak_bins: usize,
    pub engine: usize,
    pub reference: usize,
    pub failed: usize,
    pub cancelled: usize,
    pub completed: usize,
    pub published_work: usize,
    pub attempted: usize,
    pub work: usize,
    pub traversal: usize,
    pub prep_ns: u128,
    pub reuse_ns: u128,
    pub elapsed_ns: u128,
}
struct Engine {
    lab: Lab,
    w: World,
    env: EnvId,
    budget: knowledge::Budget,
    links: Vec<Link>,
    rng: Streams,
    seen: [[bool; MAX]; MAX],
    m: Metrics,
    limits: Limits,
    start: Instant,
    phase: Phase,
    log: String,
}
impl Engine {
    fn check(&self) -> Result<()> {
        if self.start.elapsed() >= WALL {
            return Err("budget: deadline");
        }
        if self.m.work > 1_000_000 {
            return Err("budget: work");
        }
        Ok(())
    }
    fn charge(&mut self, n: usize) -> Result<()> {
        // Disjoint sublimits reserve 200k per spectral lab, 20k resolution and
        // 1k physical pairs. Keep the scheduler strictly inside the balance.
        if self.m.work.saturating_add(n) > 500_000 {
            return Err("budget: scheduling");
        }
        self.m.work = self.m.work.checked_add(n).ok_or("budget: overflow")?;
        self.check()
    }
    fn track(&mut self) -> Result<()> {
        self.m.peak_bins = self.m.peak_bins.max(self.lab.retained());
        self.m.engine = self.m.engine.max(
            self.w.bytes()
                + self.lab.bytes()
                + self.links.capacity() * size_of::<Link>()
                + self.log.capacity()
                + size_of::<Self>()
                + QUEUE * size_of::<(u64, usize, usize)>(),
        );
        if self.m.engine > RESERVE / 2 || self.log.len() > 200_000 {
            return Err("budget: memory");
        }
        self.check()
    }
    fn work(&self) -> usize {
        let (f, d) = self.w.counts();
        self.m.work + self.lab.costs().work + f + d + 20_000 - self.budget.remaining()
    }
    fn run(&mut self, arm: &str) -> Result<&'static str> {
        self.phase.transition(Phase::Active)?;
        self.lab.progress.enter(Stage::Initialization)?;
        let policy = collapse::policy(arm)?;
        let mut book = if let Some(policy) = policy {
            Some(collapse::Book::new(self, policy)?)
        } else {
            None
        };
        self.lab.lazy = arm != "eager";
        for i in 0..N {
            let o = self.w.object(i)?;
            let payload = if i == N - 1 {
                None
            } else {
                if !self.lab.lazy && (i + 1) * N > self.limits.coefficients {
                    return Err("budget: coefficients");
                }
                let mut data = [0.; N];
                data[if policy.is_some() && i == 12 { 11 } else { i }] = 1.;
                let mut meta = Metadata::pattern();
                if i >= 13 {
                    meta.rate = Some(128.)
                }
                let start = Instant::now();
                let h = self
                    .lab
                    .insert(Dataset(i as u64, 1), self.env, meta, &data, "impulse")?;
                self.m.prep_ns += start.elapsed().as_nanos();
                self.m.prepared += usize::from(!self.lab.lazy);
                Some(h)
            };
            self.links.push(Link {
                id: i,
                revision: 0,
                physical: Some(i),
                fields: None,
                payload,
                env: self.env,
                anchor: i,
                depth: 0,
            });
            writeln!(
                self.log,
                "root {i} {:?} {:?} payload={}",
                o.x,
                o.v,
                payload.is_some()
            )
            .unwrap();
        }
        self.track()?;
        let initial = self.w.stats()?;
        for epoch in 1..=EPOCHS {
            self.charge(N * 8)?;
            self.lab.progress.operation = 0;
            self.lab.progress.enter(Stage::Physics)?;
            for _ in 0..if policy.is_some() { 4 } else { 1 } {
                self.w.advance(false)?;
            }
            for i in 0..N {
                let fields = self
                    .w
                    .derive(i, &mut self.lab, self.env, &mut self.budget)?;
                self.links[i].fields = Some(fields);
                self.links[i].revision = epoch;
                writeln!(
                    self.log,
                    "step {epoch} {i} {:?} eq3v1 {:?}",
                    self.w.object(i)?.x,
                    fields.get(knowledge::Field::Momentum)
                )
                .unwrap();
            }
            self.lab.progress.enter(Stage::Candidates)?;
            if let Some(b) = &mut book {
                if let Err(err) = b.cycle(self, epoch) {
                    if self.log.starts_with("GENESIS3 ") {
                        book.take().ok_or("missing book")?.finish(self)?;
                    }
                    return Err(err);
                }
            } else {
                self.schedule(epoch, arm, None)?;
            }
            self.track()?;
        }
        let end = self.w.stats()?;
        if let Some(book) = book {
            book.finish(self)?;
            let [p, l, en] = initial.drift(end)?;
            if p > 1e-10 || l > 1e-10 || en > 0.001 {
                return Err("numerical conservation");
            }
        }
        writeln!(
            self.log,
            "spatial {} {} {} {} drift {:?} pairs {:?}",
            initial.rg,
            end.rg,
            initial.nearest,
            end.nearest,
            initial.drift(end)?,
            self.w.counts()
        )
        .unwrap();
        Ok(if self.m.eligible == 0 {
            "no-eligible"
        } else {
            "epoch-limit"
        })
    }
    fn schedule(
        &mut self,
        epoch: usize,
        arm: &str,
        mut observer: Option<&mut collapse::Book>,
    ) -> Result<()> {
        // Three following entries in stable tree order. Derived information follows its anchor.
        self.m.traversal += N * 33;
        if self.m.traversal > N * 33 * EPOCHS {
            return Err("budget: traversal");
        }
        self.charge(N * 33 * 4)?;
        let order = self.w.order()?;
        let mut rank = [0; N];
        for (i, k) in order.into_iter().enumerate() {
            rank[k] = i
        }
        let mut ids = buffer(MAX)?;
        for x in &self.links {
            x.validate(
                &self.lab,
                &self.w,
                if x.physical.is_some() { epoch } else { 1 },
            )?;
            if x.payload.is_some() {
                ids.push(x.id)
            }
        }
        ids.sort_unstable_by_key(|&i| (rank[self.links[i].anchor], i));
        let mut queue = buffer(QUEUE)?;
        let random = matches!(arm, "random" | "order" | "combined");
        for (pos, &a) in ids.iter().enumerate() {
            for &b in ids.iter().skip(pos + 1).take(3) {
                if self.m.candidates >= self.limits.candidates.min(QUEUE * EPOCHS) {
                    return Err("budget: candidates");
                }
                self.charge(16)?;
                self.m.candidates += 1;
                let (i, j) = (a.min(b), a.max(b));
                if self.seen[i][j] {
                    self.m.duplicates += 1;
                    continue;
                }
                let point = |k: usize| self.w.object(self.links[k].anchor).map(|o| o.x);
                let d = point(i)? - point(j)?;
                let score = if random {
                    self.rng.draw(3)
                } else {
                    d.dot(d).to_bits()
                };
                queue.push((score, i, j));
            }
        }
        queue.sort_unstable();
        let before = self.m.events;
        for (score, i, j) in queue {
            if self.m.events - before == 5 {
                break;
            }
            self.charge(32)?;
            self.m.encounters += 1;
            let (x, y) = (self.links[i], self.links[j]);
            let a = x.payload.ok_or("missing left")?;
            let b = y.payload.ok_or("missing right")?;
            write!(self.log, "pair {epoch} {i} {j} {score} ").unwrap();
            if arm == "disabled" {
                self.m.rejected += 1;
                self.log.push_str("disabled\n");
                continue;
            }
            if let Err(reason) = self
                .lab
                .eligible(a, b, Operation::Add)
                .and_then(|_| self.lab.eligible(a, b, Operation::Multiply))
            {
                self.m.rejected += 1;
                writeln!(self.log, "reject {reason}").unwrap();
                continue;
            }
            self.m.eligible += 1;
            let op = if matches!(arm, "stochastic" | "combined") && self.rng.draw(4) & 1 != 0 {
                Operation::Multiply
            } else {
                Operation::Add
            };
            // One symmetric reaction per immutable pair within this run.
            // The catalog, environment and all payload revisions are fixed.
            self.seen[i][j] = true;
            let begin = self.work();
            self.lab.progress.operation = op.definition().key.0;
            if let Err(err) = self.transform((x, y), (a, b), op, usize::MAX) {
                self.m.rejected += 1;
                let spent = self.work() - begin;
                if err == "cancelled" {
                    self.m.cancelled = spent
                } else {
                    self.m.failed = spent
                }
                writeln!(self.log, "failed {op:?} {err}").unwrap();
                return Err(err);
            }
            self.m.published_work += self.work() - begin;
            if let Some(book) = observer.as_deref_mut() {
                book.evaluate(self)?
            }
            self.lab.progress.operation = 0;
        }
        Ok(())
    }
    fn transform(
        &mut self,
        (x, y): (Link, Link),
        (a, b): (Handle, Handle),
        op: Operation,
        ceiling: usize,
    ) -> Result<()> {
        let id = self.links.len();
        if id >= MAX {
            return Err("budget: population");
        }
        self.lab.progress.enter(Stage::Materialization)?;
        for h in [a, b] {
            let t = Instant::now();
            if self.lab.get(h)?.spectrum().is_empty()
                && self.lab.retained() / 16 + N > self.limits.coefficients
            {
                return Err("budget: coefficients");
            }
            if self.lab.prepare(h)? {
                self.m.prepared += 1;
                self.m.prep_ns += t.elapsed().as_nanos()
            } else {
                self.m.reused += 1;
                self.m.reuse_ns += t.elapsed().as_nanos()
            }
        }
        if self.lab.retained() / 16 + N > self.limits.coefficients {
            return Err("budget: coefficients");
        }
        // Precharge the bounded exact-content comparisons and independent objective.
        self.charge((self.m.events + 1) * N)?;
        self.check()?;
        let next = self.m.events + 1;
        let h = self
            .lab
            .interact_capped(next as u64, Dataset(id as u64, 1), a, b, op, ceiling)?;
        // All storage preallocated. No fallible operation between publication and association.
        let depth = x.depth.max(y.depth) + 1;
        self.links.push(Link {
            id,
            revision: 1,
            physical: None,
            fields: None,
            payload: Some(h),
            env: self.env,
            anchor: x.anchor,
            depth,
        });
        self.m.events = next;
        self.m.depth = self.m.depth.max(depth);
        self.m.prepared += 1;

        let s = self.lab.get(h)?;
        let e = s.evidence().ok_or("unpublished evidence")?;
        writeln!(
            self.log,
            "derive {id} {:?} depth={depth} err={} work={}",
            op, e.error, e.work
        )
        .unwrap();
        self.m.unique += usize::from(!self.links[N..id].iter().filter_map(|x| x.payload).any(
            |p| {
                self.lab
                    .get(p)
                    .is_ok_and(|q| q.representation().content == e.result)
            },
        ));
        let (hit, false_match) = evaluate(s.samples(), e.parents);
        self.m.hits += usize::from(hit);
        self.m.false_matches += usize::from(false_match);
        if hit {
            self.m.first_work = self.work()
        }
        Ok(())
    }
}
fn evaluate(data: &[f64], parents: [Dataset; 2]) -> (bool, bool) {
    let matches = data.len() == N
        && data
            .iter()
            .enumerate()
            .all(|(i, x)| (x - if i < 2 { 1. } else { 0. }).abs() <= 1e-10);
    let correct = parents == [Dataset(0, 1), Dataset(1, 1)];
    (matches && correct, matches && !correct)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_streams() {
        let mut a = Streams::new(42, "base");
        let mut b = Streams::new(42, "base");
        for i in 0..6 {
            a.draw(0);
            assert_eq!(a.draw(1 + i % 5), b.draw(1 + i % 5))
        }
    }
    #[test]
    fn associations() {
        let mut rng = Streams::new(42, "base");
        let w = World::new(&mut rng, "base", Instant::now()).unwrap();
        let mut lab = Lab::new(N, Meter::default()).unwrap();
        let env = lab
            .intern(Environment::classical(crate::kernel::Units::Normalized))
            .unwrap();
        let mut b = knowledge::Budget::new(1000, WALL);
        let fields = w.derive(0, &mut lab, env, &mut b).unwrap();
        let l = Link {
            id: 0,
            revision: 1,
            physical: Some(0),
            fields: Some(fields),
            payload: None,
            env,
            anchor: 0,
            depth: 0,
        };
        l.validate(&lab, &w, 1).unwrap();
        assert!(l.validate(&lab, &w, 2).is_err());
        assert!(
            Link {
                physical: None,
                ..l
            }
            .validate(&lab, &w, 1)
            .is_err()
        );
        assert!(Link { anchor: N, ..l }.validate(&lab, &w, 1).is_err());
        let foreign = Lab::new(N, Meter::default()).unwrap();
        assert!(l.validate(&foreign, &w, 1).is_err());
    }
    #[test]
    fn reconstruction_and_ownership() {
        let mut a = Lab::new(N, Meter::default()).unwrap();
        let mut b = Lab::new(N, Meter::default()).unwrap();
        a.lazy = true;
        let e = a
            .intern(Environment::classical(crate::kernel::Units::Normalized))
            .unwrap();
        let h = a
            .insert(Dataset(1, 1), e, Metadata::pattern(), &[1.; N], "x")
            .unwrap();
        assert_eq!(a.retained(), 0);
        assert!(a.prepare(h).unwrap());
        let bins = a.get(h).unwrap().spectrum().to_vec();
        assert!(!a.prepare(h).unwrap());
        assert!(b.prepare(h).is_err() && b.evict(h).is_err());
        a.evict(h).unwrap();
        assert_eq!(a.retained(), 0);
        assert!(a.prepare(h).unwrap());
        assert_eq!(bins, a.get(h).unwrap().spectrum());
    }
}
#[cfg(test)]
#[test]
fn unsupported_and_conflicting_inputs() {
    use crate::{
        kernel::Units,
        knowledge::{Field, Model, Value},
        spectral::Kind,
    };
    let mut lab = Lab::new(N, Meter::default()).unwrap();
    let mut env = Environment::classical(Units::Normalized);
    env.physical.model = Some(Model::StrongField);
    let e = lab.intern(env).unwrap();
    let mut meta = Metadata {
        kind: Kind::Measurement,
        ..Metadata::pattern()
    };
    let a = lab.insert(Dataset(0, 1), e, meta, &[1.; N], "a").unwrap();
    let b = lab.insert(Dataset(1, 1), e, meta, &[2.; N], "b").unwrap();
    assert_eq!(
        lab.eligible(a, b, Operation::Add),
        Err("unsupported physical context")
    );
    assert!(lab.eligible(a, a, Operation::Add).is_err());
    meta.dimension[0] = 1;
    let c = lab.insert(Dataset(2, 1), e, meta, &[2.; N], "c").unwrap();
    assert_eq!(lab.eligible(a, c, Operation::Add), Err("unit mismatch"));
    let mut state = knowledge::State::new(0, Units::Normalized);
    state
        .put(Field::Momentum, Value::Vector(V(1., 0., 0.)))
        .unwrap();
    assert!(
        state
            .put(Field::Momentum, Value::Vector(V(0., 1., 0.)))
            .is_err()
    );
    assert_eq!(
        state.get(Field::Momentum),
        Some(Value::Vector(V(1., 0., 0.)))
    );
}

pub use collapse::profile_schema;
mod discovery;
pub use discovery::*;
pub mod family;

pub(crate) use harvest::execute_at as scheduled;

// Observational only. Kept outside the historical engine layout.
thread_local! {static STAGE_TIME:std::cell::Cell<[u128;2]>=const{std::cell::Cell::new([0;2])};}
fn observe(k: usize, start: Instant) {
    STAGE_TIME.with(|s| {
        let mut t = s.get();
        t[k] = t[k].saturating_add(start.elapsed().as_nanos());
        s.set(t)
    })
}
pub fn take_stage_time() -> [u128; 2] {
    STAGE_TIME.with(|s| s.take())
}
pub(crate) use collapse::local_snapshot;
