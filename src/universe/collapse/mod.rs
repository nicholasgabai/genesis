//! Bounded informational neighborhoods over the integrated engine.
use super::*;
mod graph;
mod horizon;
use graph::*;
mod check;
pub(super) use check::audit;
pub(super) use horizon::audit as legacy_audit;
use horizon::*;
pub(super) const STORAGE: usize = 128 * 1024;
const POLICIES: [&str; 13] = [
    "spatial",
    "random",
    "typed",
    "radius",
    "complement",
    "hybrid",
    "collapse",
    "midpoint",
    "shared",
    "detached",
    "coin",
    "permuted",
    "direct",
];
pub(super) fn policy(arm: &str) -> Result<Option<&'static str>> {
    let Some(s) = arm.strip_prefix("g4-") else {
        return Ok(None);
    };
    let (mode, p) = s.split_once('-').ok_or("configuration")?;
    if !matches!(mode, "base" | "gravity" | "motion") {
        return Err("mode");
    }
    POLICIES
        .iter()
        .find(|&&name| name == p)
        .copied()
        .map(Some)
        .ok_or("policy")
}
pub(super) struct Book {
    policy: &'static str,
    history: History,
    positions: [V; MAX],
    anchors: [u32; MAX],
    labels: [usize; MAX],
    leaves: [u32; MAX],
    scanned: usize,
    first: [usize; 2],
    build: usize,
    decisions: usize,
    formed: usize,
    local: usize,
    unresolved: usize,
    limits: Criteria,
}
impl Book {
    pub fn new(e: &mut Engine, policy: &'static str) -> Result<Self> {
        let mut labels = std::array::from_fn(|i| i);
        if policy == "permuted" {
            for i in (1..MAX).rev() {
                let j = (e.rng.draw(5) % (i as u64 + 1)) as usize;
                labels.swap(i, j)
            }
        }
        writeln!(
            e.log,
            "structure v1 policy={policy} labels={labels:?} storage={STORAGE}"
        )
        .unwrap();
        Ok(Self {
            policy,
            history: History::new()?,
            positions: [V::default(); MAX],
            anchors: std::array::from_fn(|i| 1 << i),
            labels,
            leaves: std::array::from_fn(|i| 1 << i),
            scanned: N,
            first: [0; 2],
            build: 0,
            decisions: 0,
            formed: 0,
            local: 0,
            unresolved: 0,
            limits: Criteria::default(),
        })
    }
    fn arrange(&mut self, e: &mut Engine, id: usize, i: usize, j: usize) {
        let left = if self.policy == "coin" {
            e.rng.draw(5) & 1 == 0
        } else {
            self.labels[i] < self.labels[j]
        };
        e.links[id].anchor = e.links[if left { i } else { j }].anchor;
        self.positions[id] = (self.positions[i] + self.positions[j]) * 0.5;
        self.anchors[id] = self.anchors[i] | self.anchors[j];
    }
    pub(super) fn evaluate(&mut self, e: &Engine) -> Result<()> {
        // Observer only. The graph never reads leaves or first.
        while self.scanned < e.links.len() {
            let id = self.scanned;
            let s = e.lab.get(payload(e, id)?)?;
            let record = s.evidence().ok_or("ancestry")?;
            let [a, b] = record.parents.map(|p| p.0 as usize);
            if a >= id || b >= id || a == b {
                return Err("invalid ancestry");
            }
            let (x, y) = (self.leaves[a], self.leaves[b]);
            self.leaves[id] =
                if x & y == 0 && x != 0 && y != 0 && record.operation == Operation::Add {
                    x | y
                } else {
                    0
                };
            for (k, target) in [3, 7].into_iter().enumerate() {
                if self.first[k] == 0
                    && self.leaves[id] == target
                    && s.samples()
                        .iter()
                        .enumerate()
                        .all(|(i, &v)| (v - f64::from(i < k + 2)).abs() <= 1e-10)
                {
                    self.first[k] = e.work()
                }
            }
            self.scanned += 1;
        }
        Ok(())
    }
    fn react(
        &mut self,
        e: &mut Engine,
        epoch: usize,
        i: usize,
        j: usize,
        ceiling: usize,
    ) -> Result<()> {
        let (i, j) = (i.min(j), i.max(j));
        if i == j || e.seen[i][j] {
            return Err("duplicate interaction");
        }
        let (a, b) = (payload(e, i)?, payload(e, j)?);
        e.lab.eligible(a, b, Operation::Add)?;
        e.charge(64)?;
        e.m.encounters += 1;
        e.m.eligible += 1;
        let start = e.work();
        let id = e.links.len();
        write!(e.log, "pair {epoch} {i} {j} 0 ").unwrap();
        if e.m.events > 0 {
            if let Some(x) = e.limits.stop.and_then(|x| x.strip_prefix("late-")) {
                e.lab.progress.stop = Some(x)
            }
            if let Some(x) = e.limits.deny.and_then(|x| x.strip_prefix("late-")) {
                e.lab.progress.deny = Some(x)
            }
        }
        e.lab.progress.operation = 1;
        if let Err(err) = e.transform((e.links[i], e.links[j]), (a, b), Operation::Add, ceiling) {
            let cost = e.work() - start;
            if err == "cancelled" {
                e.m.cancelled = cost
            } else {
                e.m.failed = cost
            }
            e.m.rejected += 1;
            writeln!(e.log, "failed Add {err}").unwrap();
            return Err(err);
        }
        e.m.published_work += e.work() - start;
        e.lab.progress.operation = 0;
        e.seen[i][j] = true;
        self.arrange(e, id, i, j);
        self.evaluate(e)
    }
    pub fn cycle(&mut self, e: &mut Engine, epoch: usize) -> Result<()> {
        e.charge(32 * MAX)?;
        match self.policy {
            "spatial" | "random" => {
                e.schedule(
                    epoch,
                    if self.policy == "random" {
                        "random"
                    } else {
                        "base"
                    },
                    Some(self),
                )?;
            }
            "direct" => {
                if epoch == 1 {
                    // Deliberately informed comparator, isolated from the other policies.
                    if e.limits.candidates == 0 {
                        return Err("budget: candidates");
                    }
                    e.m.candidates += 1;
                    self.react(e, epoch, 0, 1, usize::MAX)?;
                    if e.limits.candidates == 1 {
                        return Err("budget: candidates");
                    }
                    e.m.candidates += 1;
                    self.react(e, epoch, 2, N, usize::MAX)?;
                }
            }
            _ => {
                let tick = Instant::now();
                let edges = self.graph(e, epoch)?;
                observe(0, tick);
                let start = e.m.events;
                let collapse = !matches!(self.policy, "typed" | "radius" | "complement" | "hybrid");
                for k in 0..self.history.live.len() {
                    let c = self.history.live[k];
                    let stats = self.describe(e, c, &edges)?;
                    if collapse {
                        let tick = Instant::now();
                        self.concentrate(e, c, &edges, stats, epoch, start)?;
                        observe(1, tick);
                    }
                }
                if !collapse {
                    for edge in edges.iter().filter(|a| a.fresh).take(5) {
                        self.react(e, epoch, edge.i, edge.j, usize::MAX)?
                    }
                }
            }
        }
        Ok(())
    }
    pub fn finish(mut self, e: &mut Engine) -> Result<()> {
        e.charge(2 * MAX)?;
        self.history.update(e.env, &[], &mut e.log)?;
        e.m.engine = e.m.engine.max(
            e.w.bytes()
                + e.lab.bytes()
                + e.links.capacity() * size_of::<Link>()
                + e.log.capacity()
                + size_of::<Engine>()
                + STORAGE,
        );
        if e.m.engine > RESERVE / 2 {
            return Err("budget: memory");
        }
        writeln!(e.log,"summary formed={} dissolved={} transitions={} candidates={} admitted={} rejected={} local={} unsuccessful={} first={} second={} build={} retained={}",self.history.formed,self.history.dissolved,self.history.changes,self.decisions,self.formed,self.decisions-self.formed,self.local,self.unresolved,self.first[0],self.first[1],self.build,e.lab.count()).unwrap();
        Ok(())
    }
}

pub use check::profile as profile_schema;
pub(super) use check::score;

// G11 local search consumes exactly the low eight authorized slots.
pub(crate) fn local_snapshot(owner: EnvId) -> Result<(usize, usize, u32)> {
    let mut h = History::new()?;
    let mut log = String::with_capacity(256);
    h.update(owner, &[255], &mut log)?;
    let c = h.live[0];
    h.resolve(c)?;
    Ok((c.id, c.rev, c.mask))
}
