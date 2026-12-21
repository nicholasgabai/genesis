use super::*;
use crate::{Result, buffer, kernel::WALL};
use std::time::{Duration, Instant};
pub const ENV_LIMIT: usize = 64;
pub const WORK_LIMIT: usize = 1_000_000;
pub struct Budget {
    left: usize,
    start: Instant,
    wall: Duration,
}
impl Budget {
    pub fn new(work: usize, wall: Duration) -> Self {
        Self {
            left: work.min(WORK_LIMIT),
            start: Instant::now(),
            wall: wall.min(WALL),
        }
    }
    pub fn remaining(&self) -> usize {
        self.left
    }
    pub fn cancel(&mut self) {
        self.wall = Duration::ZERO
    }
    pub(crate) fn charge(&mut self, n: usize) -> Result<()> {
        if self.start.elapsed() >= self.wall {
            return Err("budget: deadline");
        }
        self.left = self.left.checked_sub(n).ok_or("budget: work")?;
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Scan,
    Indexed,
    Cached,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Matches(pub(super) u16);
impl Matches {
    pub fn iter(self) -> impl Iterator<Item = &'static Equation> {
        let mut bits = self.0;
        std::iter::from_fn(move || {
            if bits == 0 {
                return None;
            }
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            RULES.get(i)
        })
    }
}
#[derive(Clone, Copy, Default)]
pub struct Cache {
    candidates: Option<(u16, Matches)>,
    plan: Option<(u16, EnvId, Matches)>,
    pub candidate_hits: usize,
    pub plan_hits: usize,
    pub queries: usize,
}
use std::sync::atomic::{AtomicU64, Ordering};
static NEXT: AtomicU64 = AtomicU64::new(1);
fn allocate(counter: &AtomicU64) -> Result<u64> {
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |x| x.checked_add(1))
        .map_err(|_| "identity exhaustion")
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct EnvId {
    owner: u64,
    slot: u16,
    revision: u16,
}
impl std::fmt::Debug for EnvId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnvId")
            .field("slot", &self.slot)
            .field("revision", &self.revision)
            .finish_non_exhaustive()
    }
}
pub struct Registry {
    owner: u64,
    envs: Vec<Environment>,
    postings: [u16; 16],
    required: [u16; 11],
    cache: Cache,
}
impl Registry {
    pub fn new() -> Result<Self> {
        let mut postings = [0u16; 16];
        let mut required = [0; 11];
        check_catalog(&RULES.each_ref().map(|r| r.key))?;
        for (i, r) in RULES.iter().enumerate() {
            if !r.dimensions_match() {
                return Err("inconsistent equation dimensions");
            }
            required[i] = r.mask();
            for &f in r.inputs {
                postings[f as usize] |= 1 << i
            }
        }
        Ok(Self {
            owner: allocate(&NEXT)?,
            envs: buffer(ENV_LIMIT)?,
            postings,
            required,
            cache: Cache::default(),
        })
    }
    pub fn bytes(&self) -> usize {
        size_of::<Self>() + self.envs.capacity() * size_of::<Environment>()
    }
    pub fn intern(&mut self, e: Environment) -> Result<EnvId> {
        e.validate()?;
        if let Some(i) = self.envs.iter().position(|x| x == &e) {
            return Ok(self.handle(i));
        }
        if self.envs.len() == ENV_LIMIT {
            return Err("budget: environments");
        }
        let id = self.handle(self.envs.len());
        self.envs.push(e);
        Ok(id)
    }
    fn handle(&self, i: usize) -> EnvId {
        EnvId {
            owner: self.owner,
            slot: i as u16,
            revision: 1,
        }
    }
    pub fn environment(&self, id: EnvId) -> Result<&Environment> {
        if id.owner != self.owner {
            return Err("identity: foreign registry");
        }
        if id.revision != 1 {
            return Err("identity: stale revision");
        }
        self.envs
            .get(id.slot as usize)
            .ok_or("identity: unknown environment")
    }
    pub fn environments(&self) -> impl Iterator<Item = &Environment> {
        self.envs.iter()
    }
    pub fn local_row(&self, id: EnvId) -> Result<(u16, u16)> {
        self.environment(id)?;
        Ok((id.slot, id.revision))
    }
    pub fn applicability(&self, key: Key, s: &State, id: EnvId) -> Result<Decision> {
        let e = self.environment(id)?;
        Ok(equation(key)?.applicability(s, e))
    }
    pub fn execute(
        &self,
        key: Key,
        s: &State,
        id: EnvId,
    ) -> Result<std::result::Result<Value, Decision>> {
        let e = self.environment(id)?;
        Ok(equation(key)?.evaluate(s, e))
    }
    pub fn cache(&self) -> Cache {
        self.cache
    }
    pub fn clear(&mut self) {
        self.cache = Cache::default()
    }
    fn indexed(&self, mut mask: u16) -> Matches {
        let available = mask;
        let mut bits = 0;
        while mask != 0 {
            bits |= self.postings[mask.trailing_zeros() as usize];
            mask &= mask - 1
        }
        let mut out = 0;
        while bits != 0 {
            let i = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            if self.required[i] & !available == 0 {
                out |= 1 << i
            }
        }
        Matches(out)
    }
    pub fn resolve(&mut self, s: &State, id: EnvId, mode: Mode, b: &mut Budget) -> Result<Matches> {
        let e = *self.environment(id)?;
        b.charge(1)?;
        if e.physical.units != s.units() {
            return Err("unit mismatch");
        }
        if mode == Mode::Scan {
            b.charge(RULES.len())?;
            let mut out = 0;
            for (i, r) in RULES.iter().enumerate() {
                if r.applicability(s, &e) == Decision::Applicable {
                    out |= 1 << i
                }
            }
            return Ok(Matches(out));
        }
        let mask = s.mask();
        let cached = mode == Mode::Cached;
        let candidate = if cached
            && let Some((m, h)) = self.cache.candidates
            && m == mask
        {
            self.cache.candidate_hits = self.cache.candidate_hits.saturating_add(1);
            h
        } else {
            b.charge(mask.count_ones() as usize + RULES.len())?;
            self.indexed(mask)
        };
        if cached {
            self.cache.queries = self.cache.queries.saturating_add(1);
            self.cache.candidates = Some((mask, candidate));
            if let Some((m, k, h)) = self.cache.plan
                && m == mask
                && k == id
            {
                self.cache.plan_hits = self.cache.plan_hits.saturating_add(1);
                return Ok(h);
            }
        }
        b.charge(candidate.0.count_ones() as usize)?;
        let mut out = 0;
        for r in candidate.iter() {
            if r.applicability(s, &e) == Decision::Applicable {
                out |= 1 << (r.key.0 - 1)
            }
        }
        let out = Matches(out);
        if cached {
            self.cache.plan = Some((mask, id, out))
        }
        Ok(out)
    }
}

// One exclusive synchronous suballocation. The parent is inaccessible
// until unused work is returned, even on an early Result exit.
pub(super) struct Reservation<'a> {
    parent: &'a mut Budget,
    child: Budget,
    limit: usize,
}
impl Budget {
    pub(super) fn reserve(&mut self, limit: usize) -> Result<Reservation<'_>> {
        self.charge(limit)?;
        let child = Budget {
            left: limit,
            start: self.start,
            wall: self.wall,
        };
        Ok(Reservation {
            parent: self,
            child,
            limit,
        })
    }
}
impl Reservation<'_> {
    pub(super) fn budget(&mut self) -> &mut Budget {
        &mut self.child
    }
}
impl Drop for Reservation<'_> {
    fn drop(&mut self) {
        // Both operands are bounded by WORK_LIMIT and their sum by
        // the balance before reservation.
        self.parent.left += self.child.left.min(self.limit);
        self.parent.wall = self.parent.wall.min(self.child.wall);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_and_unknown() {
        let mut r = Registry::new().unwrap();
        let id = r
            .intern(Environment::classical(crate::kernel::Units::Normalized))
            .unwrap();
        assert_eq!(
            r.environment(EnvId { revision: 2, ..id }),
            Err("identity: stale revision")
        );
        assert_eq!(
            r.environment(EnvId { slot: 1, ..id }),
            Err("identity: unknown environment")
        );
        assert!(allocate(&AtomicU64::new(u64::MAX)).is_err());
    }
}
