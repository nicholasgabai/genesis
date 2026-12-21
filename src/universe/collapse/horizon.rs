use super::*;
const LOCAL_BYTES: usize = 32 * 1024;
const PER_ADD: usize = 4096;
pub(super) struct Criteria {
    pub minimum: u32,
    pub density: f64,
    pub persistence: usize,
    pub quota: usize,
}
impl Default for Criteria {
    fn default() -> Self {
        Self {
            minimum: 3,
            density: 0.1,
            persistence: 2,
            quota: 3 * PER_ADD,
        }
    }
}
#[derive(Debug, PartialEq)]
enum Life {
    Candidate,
    Formed,
    Active,
    Completed,
    Failed,
    Resolved,
    Exhausted,
    Rejected,
    Cancelled,
    Dissolved,
}
impl Life {
    fn go(&mut self, next: Life) -> Result<()> {
        use Life::*;
        if !matches!(
            (&*self, &next),
            (Candidate, Formed | Rejected | Cancelled)
                | (Formed, Active)
                | (
                    Active,
                    Completed | Failed | Resolved | Exhausted | Cancelled | Rejected
                )
                | (
                    Completed | Failed | Rejected | Resolved | Exhausted | Cancelled,
                    Dissolved
                )
        ) {
            return Err("collapse transition");
        }
        *self = next;
        Ok(())
    }
}
pub(super) struct Features {
    unique: usize,
    density: f64,
    fresh: usize,
    complement: f64,
}
impl Criteria {
    fn reason(
        &self,
        c: Cluster,
        f: &Features,
        slots: usize,
        available: usize,
    ) -> Option<&'static str> {
        if c.mask.count_ones() < self.minimum {
            Some("membership")
        } else if f.density < self.density {
            Some("density")
        } else if c.age < self.persistence {
            Some("persistence")
        } else if f.unique * 2 < (c.mask.count_ones() as usize) {
            Some("redundant")
        } else if f.fresh == 0 || f.complement <= 0. {
            Some("no-complement")
        } else if self.quota < PER_ADD || available < self.quota || slots == 0 {
            Some("quota")
        } else {
            None
        }
    }
}
// 2 input caches, one private output, FFT bins, Rc header, bounded evidence
// and temporary bookkeeping. Signals and links have preallocated slots.
fn reserve(base: usize, used: usize, scratch: usize, quota: usize) -> Result<usize> {
    let bytes = quota
        .checked_sub(scratch)
        .and_then(|x| x.checked_sub(4096))
        .ok_or("budget: local memory")?;
    let ceiling = base.checked_add(bytes).ok_or("budget: overflow")?;
    if used
        .checked_add(2 * N * 16 + N * 24 + 40)
        .is_none_or(|b| b > ceiling)
    {
        return Err("budget: local memory");
    }
    Ok(ceiling)
}
struct Snapshot {
    cluster: Cluster,
    handles: Vec<Handle>,
    parent: [u8; 16],
    occurrence: usize,
    quota: usize,
    deadline: Instant,
}
impl Snapshot {
    fn verify(&self, e: &Engine, history: &History) -> Result<()> {
        history.resolve(self.cluster)?;
        if self.parent != e.lab.namespace()
            || self.cluster.owner != e.env
            || self.occurrence == 0
            || self.handles.len() != self.cluster.mask.count_ones() as usize
        {
            return Err("boundary identity");
        }
        e.lab.canonical(e.env)?;
        for (i, h) in members(self.cluster.mask).zip(&self.handles) {
            if payload(e, i)? != *h {
                return Err("foreign member");
            }
        }
        if Instant::now() >= self.deadline {
            return Err("budget: deadline");
        }
        Ok(())
    }
}
impl Book {
    pub(super) fn describe(
        &mut self,
        e: &mut Engine,
        c: Cluster,
        edges: &[Edge],
    ) -> Result<Features> {
        let n = c.mask.count_ones() as usize;
        let cost = n * n * N + edges.len() + n + MAX;
        e.charge(cost)?;
        self.build += cost;
        let mut unique = 0;
        for i in members(c.mask) {
            let a = e.lab.get(payload(e, i)?)?.representation().content;
            let mut found = false;
            for j in members(c.mask).take_while(|&j| j < i) {
                if e.lab.get(payload(e, j)?)?.representation().content == a {
                    found = true;
                    break;
                }
            }
            unique += usize::from(!found)
        }
        let (mut count, mut fresh, mut comp, mut concentration) = (0, 0, 0., 0.);
        for a in edges.iter().filter(|a| a.inside(c.mask)) {
            count += 1;
            concentration += 1. / (1. + a.distance);
            if a.fresh && a.complement > 0. {
                fresh += 1;
                comp += a.complement
            }
        }
        let density = (2 * count) as f64 / (n * (n - 1)).max(1) as f64;
        let complement = comp / fresh.max(1) as f64;
        let prior = members(c.mask).filter(|&i| i >= N).count();
        let hit_rate = if prior == 0 {
            0.
        } else {
            members(c.mask)
                .filter(|&i| i >= N && matches!(self.leaves[i], 3 | 7))
                .count() as f64
                / prior as f64
        };
        writeln!(e.log,"features {} {} n={n} prior_fraction={hit_rate} unique={unique} density={density} concentration={} compatible={count} fresh={fresh} redundancy={} complement={complement} remaining={}",c.id,c.rev,concentration/count.max(1)as f64,1.-unique as f64/n as f64,1_000_000-e.work()).unwrap();
        Ok(Features {
            unique,
            density,
            fresh,
            complement,
        })
    }
    pub(super) fn concentrate(
        &mut self,
        e: &mut Engine,
        c: Cluster,
        edges: &[Edge],
        f: Features,
        epoch: usize,
        start: usize,
    ) -> Result<()> {
        use Life::*;
        self.decisions += 1;
        let id = self.decisions;
        e.charge(MAX + edges.len())?;
        let slots = 5 - (e.m.events - start);
        let available = (500_000 - e.m.work).min(200_000 - e.lab.costs().work);
        let current = e.log.starts_with("GENESIS3 ");
        if current {
            writeln!(
                e.log,
                "parent {id} scheduler={} spectral={} bytes={LOCAL_BYTES} operations=3",
                e.m.work,
                e.lab.costs().work
            )
            .unwrap();
        }
        let mut life = Candidate;
        writeln!(e.log,"decision {id} {} {} Candidate available={available} slots={slots} minimum={} density={} persistence={} quota={}",c.id,c.rev,self.limits.minimum,self.limits.density,self.limits.persistence,self.limits.quota).unwrap();
        if let Some(reason) = self.limits.reason(c, &f, slots, available) {
            life.go(Rejected)?;
            writeln!(e.log, "close {id} Rejected {reason} Dissolved").unwrap();
            return life.go(Dissolved);
        }
        if let Err(err) = e.lab.progress.enter(Stage::Formation) {
            life.go(if err == "cancelled" {
                Cancelled
            } else {
                Rejected
            })?;
            writeln!(e.log, "close {id} {life:?} interruption Dissolved").unwrap();
            life.go(Dissolved)?;
            return Err(err);
        }
        let mut handles = buffer(MAX)?;
        for i in members(c.mask) {
            handles.push(payload(e, i)?)
        }
        let snapshot = Snapshot {
            cluster: c,
            handles,
            parent: e.lab.namespace(),
            occurrence: id,
            quota: self.limits.quota,
            deadline: e.start + WALL,
        };
        snapshot.verify(e, &self.history)?;
        life.go(Formed)?;
        self.formed += 1;
        let baseline = e.work();
        let bytes = e.lab.bytes();
        let before = e.m.events;
        writeln!(e.log,"open {id} Formed Active members={} operation=1v1 bytes={LOCAL_BYTES} work={} deadline=parent",c.mask,snapshot.quota).unwrap();
        life.go(Active)?;
        let mut failure = None;
        for a in edges
            .iter()
            .filter(|a| a.inside(c.mask) && a.fresh && a.complement > 0.)
        {
            if e.m.events - before >= slots.min(3)
                || snapshot.quota - (e.work() - baseline) < PER_ADD
            {
                break;
            }
            snapshot.verify(e, &self.history)?;
            // The 16-sample Add envelope is exclusive until this call returns.
            // Preallocated scratch is charged against the snapshot but never allocated twice.
            let ceiling = reserve(bytes, e.lab.bytes(), e.lab.scratch(), LOCAL_BYTES)?;
            let fixed = MAX + 64 + (e.m.events + 1) * N;
            let spectral = PER_ADD.checked_sub(fixed).ok_or("budget: local work")?;
            let prev = e.lab.meter.restrict(spectral)?;
            let begin = e.work();
            let held = e.lab.bytes();
            let result = e
                .charge(MAX)
                .and_then(|()| self.react(e, epoch, a.i, a.j, ceiling));
            e.lab.meter.restore(prev);
            if current {
                writeln!(
                    e.log,
                    "attempt {id} work={} bytes={} end={}",
                    e.work() - begin,
                    e.lab.bytes() - held,
                    e.work()
                )
                .unwrap();
            }
            if let Err(err) = result {
                // Include failed preparation and admission in this attempt's disposition.
                if current {
                    if err == "cancelled" {
                        e.m.cancelled = e.work() - begin
                    } else {
                        e.m.failed = e.work() - begin
                    }
                }
                failure = Some(err);
                break;
            }
        }
        let spent = e.work() - baseline;
        let count = e.m.events - before;
        self.local += count;
        let useful = self
            .first
            .iter()
            .filter(|&&w| w > baseline && w <= e.work())
            .count();
        let remaining = f.fresh.checked_sub(count).ok_or("local count")?;
        let event = if let Some(reason) = failure {
            Event::classify(reason)
        } else if remaining > 0 {
            Event::EventLimit
        } else {
            Event::NoEligible
        };
        let state = if current {
            match event.phase() {
                Phase::Exhausted => Exhausted,
                Phase::Cancelled => Cancelled,
                Phase::Completed => Completed,
                _ => Failed,
            }
        } else {
            match failure {
                Some("cancelled") => Cancelled,
                Some(_) => Rejected,
                None if useful > 0 => Resolved,
                None => Exhausted,
            }
        };
        life.go(state)?;
        self.unresolved += usize::from(useful == 0);
        let class = if useful > 0 {
            "convergent"
        } else if count > 0 {
            "generative-candidate"
        } else {
            "evaporative"
        };
        writeln!(e.log,"return {id} {life:?} {class} published={count} useful={useful} spent={spent} unused={} retained={} Dissolved",snapshot.quota.checked_sub(spent).ok_or("local work")?,e.lab.bytes()-bytes).unwrap();
        if current {
            writeln!(e.log,"outcome {id} {event:?} remaining={remaining} first={} second={} released_bytes={} retained_bytes={}",self.first[0],self.first[1],LOCAL_BYTES.checked_sub(e.lab.bytes()-bytes).ok_or("memory return")?,e.lab.bytes()-bytes).unwrap();
        }
        life.go(Dissolved)?;
        if let Some(err) = failure {
            return Err(err);
        }
        Ok(())
    }
}
pub(crate) fn audit(t: &str) -> Result<()> {
    let mut active = None;
    let mut published = 0;
    for line in t.lines() {
        let mut it = line.split_whitespace();
        let tag = it.next();
        if tag == Some("pair") && active.is_some() && line.contains(" derive ") {
            published += 1
        }
        if !matches!(tag, Some("open" | "return")) {
            continue;
        }
        let id = it.next().ok_or("occurrence")?;
        let n = |name: &str| {
            line.split_whitespace()
                .filter_map(|w| w.split_once('='))
                .find(|p| p.0 == name)
                .and_then(|p| p.1.parse::<usize>().ok())
                .ok_or("local ledger")
        };
        if tag == Some("open") {
            if active.is_some() || n("bytes")? != LOCAL_BYTES {
                return Err("nested boundary");
            }
            active = Some((id, n("work")?));
            published = 0;
        } else {
            let (old, quota) = active.take().ok_or("unmatched boundary")?;
            if id != old
                || n("spent")?.checked_add(n("unused")?) != Some(quota)
                || published > 3
                || n("published")? != published
                || n("retained")? > LOCAL_BYTES
                || line.contains("Resolved") != (n("useful")? > 0)
            {
                return Err("local accounting");
            }
        }
    }
    if active.is_some() {
        return Err("open boundary");
    }
    Ok(())
}
#[cfg(test)]
#[test]
fn gates() {
    let c = Cluster {
        owner: Lab::new(N, Meter::default())
            .unwrap()
            .intern(Environment::classical(crate::kernel::Units::Normalized))
            .unwrap(),
        id: 1,
        rev: 2,
        age: 2,
        mask: 15,
    };
    let mut f = Features {
        unique: 4,
        density: 1.,
        fresh: 2,
        complement: 1.,
    };
    let gate = Criteria::default();
    assert!(gate.reason(c, &f, 3, 20000).is_none());
    assert_eq!(gate.reason(c, &f, 3, 0), Some("quota"));
    f.unique = 1;
    assert_eq!(gate.reason(c, &f, 3, 20000), Some("redundant"));
    f.unique = 4;
    f.density = 0.01;
    assert_eq!(gate.reason(c, &f, 3, 20000), Some("density"));
    f.density = 1.;
    f.fresh = 0;
    assert_eq!(gate.reason(c, &f, 3, 20000), Some("no-complement"));
}

#[cfg(test)]
fn setup() -> Engine {
    let start = Instant::now();
    let mut rng = Streams::new(42, "base");
    let w = World::new(&mut rng, "base", start).unwrap();
    let mut lab = Lab::new(N, Meter::default()).unwrap();
    let env = lab
        .intern(Environment::classical(crate::kernel::Units::Normalized))
        .unwrap();
    let mut e = Engine {
        lab,
        w,
        env,
        budget: knowledge::Budget::new(20_000, WALL),
        links: buffer(MAX).unwrap(),
        rng,
        seen: [[false; MAX]; MAX],
        m: Metrics::default(),
        limits: Limits::default(),
        start,
        phase: Phase::Initialized,
        log: String::new(),
    };
    e.run("disabled").unwrap();
    e
}

#[test]
fn local_caps_before_publication() {
    let mut e = setup();
    let mut book = Book::new(&mut e, "detached").unwrap();
    let base = (e.lab.count(), e.links.len(), e.m.events);
    let old = e.lab.meter.restrict(0).unwrap();
    assert_eq!(
        book.react(&mut e, 1, 0, 1, usize::MAX),
        Err("budget: spectral work")
    );
    e.lab.meter.restore(old);
    assert_eq!(base, (e.lab.count(), e.links.len(), e.m.events));
    assert_eq!(book.react(&mut e, 1, 0, 1, 0), Err("budget: local memory"));
    assert_eq!(base, (e.lab.count(), e.links.len(), e.m.events));
    assert!(!e.seen[0][1]);
    book.react(&mut e, 1, 0, 1, usize::MAX).unwrap();
    assert_eq!(e.m.events, 1);
    assert!(book.react(&mut e, 1, 0, 0, usize::MAX).is_err());
    assert_eq!(e.m.events, 1);
}
#[test]
fn snapshot_substitution() {
    let mut a = setup();
    let b = setup();
    let mut h = History::new().unwrap();
    h.update(a.env, &[7, 14], &mut String::new()).unwrap();
    let mut snapshot = Snapshot {
        cluster: h.live[0],
        handles: (0..3).map(|i| payload(&a, i).unwrap()).collect(),
        parent: a.lab.namespace(),
        occurrence: 1,
        quota: PER_ADD,
        deadline: a.start + WALL,
    };
    snapshot.verify(&a, &h).unwrap();
    snapshot.handles[1] = payload(&b, 1).unwrap();
    assert!(snapshot.verify(&a, &h).is_err());
    snapshot.handles[1] = snapshot.handles[0];
    assert!(snapshot.verify(&a, &h).is_err());
    snapshot.handles[1] = payload(&a, 1).unwrap();
    a.env = b.env;
    assert!(snapshot.verify(&a, &h).is_err());
}
#[test]
fn reservation_boundary() {
    let min = 4096 + 512 + 2 * N * 16 + N * 24 + 40;
    assert!(reserve(0, 0, 512, min - 1).is_err());
    assert!(reserve(0, 0, 512, min).is_ok());
    assert!(reserve(usize::MAX, 0, 0, LOCAL_BYTES).is_err());
    assert!(reserve(0, usize::MAX, 0, LOCAL_BYTES).is_err());
}
