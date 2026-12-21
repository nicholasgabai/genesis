//! Bounded private lanes, oldest-first publication and a common start instant.
use crate::{
    Result, buffer,
    kernel::{MAX_BYTES, WALL},
    knowledge::*,
    spectral::{C, Meter, Method, Transform},
    universe::{self, family},
};
use std::{
    io::Read,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Instant,
};
const COUNT: usize = 8;
const STACK: usize = 2 << 20;
const BAD: &str = "job contract";
#[derive(Clone, Copy, Debug)]
pub enum Kind<'a> {
    Query,
    Many,
    Fourier,
    World,
    Check(&'a str),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Id(EnvId, usize);
#[derive(Clone, Copy)]
struct Job<'a> {
    id: Id,
    kind: Kind<'a>,
    seed: u64,
    dependency: Option<Id>,
}
impl Job<'_> {
    fn quota(self) -> (usize, usize) {
        match self.kind {
            Kind::Query => (512, 1 << 20),
            Kind::Many => (100000, 1 << 20),
            Kind::Fourier => (100000, 1 << 20),
            _ => (1000000, 8 << 20),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Evidence {
    pub result: [u64; 3],
    pub work: usize,
    pub bytes: usize,
}
#[derive(Default)]
pub struct Report<'a> {
    history: Vec<Job<'a>>,
    pub namespace: u128,
    pub reserved: usize,
    pub consumed: usize,
    pub returned: usize,
    pub bytes: usize,
    pub released: usize,
    pub failed: usize,
    pub fault: Option<&'static str>,
    pub committed: Vec<Evidence>,
    pub fork: u128,
    pub wait: u128,
    pub publish: u128,
    pub total: u128,
    pub widths: usize,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Point {
    Dispatch,
    Compute,
    Validate,
    Publish,
    Panic,
}
pub struct Batch<'a> {
    owner: EnvId,
    jobs: Vec<Job<'a>>,
    start: Instant,
    cancel: std::sync::Arc<AtomicBool>,
    ns: u128,
    fault: Option<(usize, Point)>,
    limit: usize,
    memory: usize,
}
pub fn capacity() -> usize {
    thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(2)
}
impl<'a> Batch<'a> {
    pub fn new() -> Result<Self> {
        let start = Instant::now();
        let mut raw = [0; 16];
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut raw))
            .map_err(|_| "occurrence")?;
        let owner =
            Registry::new()?.intern(Environment::classical(crate::kernel::Units::Normalized))?;
        Ok(Self {
            owner,
            jobs: buffer(COUNT)?,
            start,
            cancel: std::sync::Arc::new(false.into()),
            ns: u128::from_be_bytes(raw),
            fault: None,
            limit: 8_000_000,
            memory: MAX_BYTES,
        })
    }
    pub fn add(&mut self, kind: Kind<'a>, seed: u64, dependency: Option<Id>) -> Result<Id> {
        let i = self.jobs.len();
        if i == COUNT
            || dependency.is_some_and(|Id(o, k)| o != self.owner || k >= i)
            || matches!(kind,Kind::Check(t) if t.len()>2048)
        {
            return Err(BAD);
        }
        let id = Id(self.owner, i);
        self.jobs.push(Job {
            id,
            kind,
            seed,
            dependency,
        });
        Ok(id)
    }
    pub fn cancellation(&self) -> std::sync::Arc<AtomicBool> {
        self.cancel.clone()
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release)
    }
    pub fn adaptive(&self) -> usize {
        if self.jobs.len() < 2 || self.jobs.iter().all(|j| matches!(j.kind, Kind::Query)) {
            1
        } else {
            capacity().min(2)
        }
    }
    fn guard(&self, j: Job<'_>, point: Point) -> Result<()> {
        if self.fault == Some((j.id.1, point)) {
            self.cancel()
        }
        if self.cancel.load(Ordering::Acquire) {
            return Err("cancelled");
        }
        if self.start.elapsed() >= WALL {
            return Err("deadline");
        }
        Ok(())
    }
    fn compute(&self, j: Job<'_>) -> Result<Evidence> {
        let (quota, space) = j.quota();
        let mut out = Evidence::default();
        self.guard(j, Point::Dispatch)?;
        if self.fault == Some((j.id.1, Point::Panic)) {
            panic!("injected panic")
        }
        let wall = || WALL.saturating_sub(self.start.elapsed());
        match j.kind {
            Kind::Query | Kind::Many => {
                let n = if matches!(j.kind, Kind::Query) {
                    1
                } else {
                    256
                };
                let mut b = Budget::new(quota, wall());
                for k in 0..n {
                    let draw = j.seed.wrapping_add(k);
                    let ans = family::solve(
                        family::problem("energy", draw)?,
                        "indexed",
                        [None; 2],
                        draw,
                        &mut b,
                    )?;
                    self.guard(j, Point::Compute)?;
                    let y = ans.value.ok_or(BAD)?;
                    let x = (draw >> 8) % 13 + 1;
                    if y != 12.5 * (draw % 31 + 1) as f64 * (x * x) as f64 {
                        return Err("energy");
                    }
                    out.result[0] = out.result[0].wrapping_add(y.to_bits().rotate_left(k as u32));
                    out.result[1] += 1;
                    out.bytes = out.bytes.max(ans.peak);
                }
                out.work = quota - b.remaining() + n as usize;
            }
            Kind::Fourier => {
                const N: usize = 4096;
                let mut x = buffer(N)?;
                x.resize(N, C::default());
                let pos = j.seed as usize % N;
                x[pos] = C(1., 0.);
                let mut tx = Transform::new(N)?;
                let mut meter = Meter::new(quota, wall());
                let spec = tx.apply(&x, Method::Fft, false, &mut meter)?;
                self.guard(j, Point::Compute)?;
                for (k, &v) in spec.iter().enumerate() {
                    let phase = -std::f64::consts::TAU * ((pos * k) % N) as f64 / N as f64;
                    if (v - C::cis(phase)).abs() > 1e-10 {
                        return Err("transform");
                    }
                    out.result[0] ^= v.0.to_bits().rotate_left((k % 64) as u32);
                    out.result[1] ^= v.1.to_bits().rotate_left((k % 64) as u32);
                }
                out.bytes = tx.bytes() + N * size_of::<C>();
                out.work = meter.costs().work + N;
            }
            Kind::World => {
                let x = universe::scheduled(
                    j.seed,
                    family::ROOT,
                    universe::Limits::default(),
                    Some((self.ns ^ j.id.1 as u128).to_be_bytes()),
                    false,
                    self.start,
                )?;
                self.guard(j, Point::Compute)?;
                if x.phase != universe::Phase::Completed {
                    return Err("world");
                }
                out.result = [x.m.events as u64, x.m.hits as u64, x.m.depth as u64];
                out.work = x.m.work;
                out.bytes = x.m.engine;
            }
            Kind::Check(text) => {
                let cost = family::scheduled_verify(text, self.start)?;
                self.guard(j, Point::Compute)?;
                out.result = [cost as u64, 1, 0];
                out.work = cost + 2048;
                out.bytes = space;
            }
        }
        self.guard(j, Point::Validate)?;
        if out.work > quota - 4 || out.bytes > space {
            return Err(BAD);
        }
        Ok(out)
    }
    pub fn run(self, p: usize) -> Result<Report<'a>> {
        if !matches!(p, 1 | 2) || p > capacity() || self.jobs.is_empty() {
            return Err(BAD);
        }
        let mut r = Report {
            namespace: self.ns,
            widths: p,
            bytes: 65536 + STACK * (p - 1),
            committed: buffer(COUNT)?,
            ..Report::default()
        };
        for j in &self.jobs {
            let (w, b) = j.quota();
            r.reserved += w;
            r.bytes += b;
        }
        if r.reserved > self.limit || r.bytes > self.memory {
            return Err("reservation");
        }
        let mut i = 0;
        while i < self.jobs.len() {
            if let Err(e) = self.guard(self.jobs[i], Point::Dispatch) {
                r.fault = Some(e);
                break;
            }
            let mut n = 1;
            while n < p
                && i + n < self.jobs.len()
                && self.jobs[i + n].dependency.is_none_or(|d| d.1 < i)
            {
                n += 1
            }
            let chunk = &self.jobs[i..i + n];
            let mut slots = [Err("unstarted"); 2];
            let run = |j| std::panic::catch_unwind(|| self.compute(j)).unwrap_or(Err("panic"));
            thread::scope(|scope| {
                let begin = Instant::now();
                let mut workers = [const { None }; 1];
                for (k, &j) in chunk.iter().enumerate().skip(1) {
                    workers[k - 1] = thread::Builder::new()
                        .stack_size(STACK)
                        .spawn_scoped(scope, move || run(j))
                        .ok();
                }
                r.fork += begin.elapsed().as_nanos();
                slots[0] = run(chunk[0]);
                let t = Instant::now();
                for (slot, handle) in slots[1..n].iter_mut().zip(workers) {
                    *slot = handle.map_or(Err("spawn"), |h| h.join().unwrap_or(Err("panic")));
                }
                r.wait += t.elapsed().as_nanos();
            });
            let t = Instant::now();
            for (&j, &result) in chunk.iter().zip(&slots) {
                let cost = result.map_or(j.quota().0, |x| x.work + 4);
                r.consumed += cost;
                match result.and_then(|v| {
                    self.guard(j, Point::Publish)?;
                    Ok(v)
                }) {
                    Ok(v) if r.fault.is_none() && r.committed.len() == j.id.1 => {
                        r.committed.push(v)
                    }
                    other => {
                        r.failed += cost;
                        if r.fault.is_none() {
                            r.fault = Some(other.err().unwrap_or(BAD))
                        }
                    }
                }
            }
            r.publish += t.elapsed().as_nanos();
            i += n;
            if r.fault.is_some() {
                break;
            }
        }
        r.returned = r.reserved.checked_sub(r.consumed).ok_or(BAD)?;
        r.history = self.jobs;
        r.released = r.bytes
            - r.history.capacity() * size_of::<Job>()
            - size_of::<Report>()
            - r.committed.capacity() * size_of::<Evidence>();
        r.total = self.start.elapsed().as_nanos();
        Ok(r)
    }
}

impl<'a> Report<'a> {
    pub fn origin(&self, i: usize) -> Option<(u128, usize, Kind<'a>, u64, Option<usize>)> {
        let j = self.history.get(i)?;
        Some((
            self.namespace,
            j.id.1,
            j.kind,
            j.seed,
            j.dependency.map(|x| x.1),
        ))
    }
    pub fn reconciled(&self) -> bool {
        self.consumed.checked_add(self.returned) == Some(self.reserved)
            && self.released <= self.bytes
            && self.committed.len() <= self.history.len()
            && self
                .committed
                .iter()
                .try_fold(self.failed, |a, x| a.checked_add(x.work)?.checked_add(4))
                == Some(self.consumed)
    }
}
#[cfg(test)]
mod tests;

impl Batch<'_> {
    /// Consume an empty batch for a single synchronous parent-controlled job.
    pub(crate) fn serial(self, bytes: usize, work: usize) -> Result<(u128, Instant, Budget)> {
        if !self.jobs.is_empty()
            || bytes > self.memory
            || work > self.limit
            || work > WORK_LIMIT
            || self.cancel.load(Ordering::Acquire)
        {
            return Err(BAD);
        }
        Ok((
            self.ns,
            self.start,
            Budget::new(work, WALL.saturating_sub(self.start.elapsed())),
        ))
    }
}
