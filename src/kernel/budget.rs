use crate::{Result, matter::MAX_MIX};
use std::time::{Duration, Instant};
pub const MAX_N: usize = 10000;
pub const MAX_STEPS: usize = 10000;
pub const MAX_PAIRS: usize = 100_000_000;
pub const MAX_BYTES: usize = 256 * 1024 * 1024;
pub const WALL: Duration = Duration::from_secs(30);
pub fn estimate(n: usize) -> Result<usize> {
    n.checked_mul(86 + 4 * 24 + 8)
        .and_then(|b| b.checked_add(MAX_MIX * (24 + 118 * 16)))
        .ok_or("budget: allocation overflow")
}
pub fn plan(n: usize, steps: usize) -> Result<usize> {
    if n > MAX_N {
        return Err("budget: objects");
    }
    if steps > MAX_STEPS {
        return Err("budget: steps");
    }
    if estimate(n)? > MAX_BYTES {
        return Err("budget: allocation");
    }
    let pairs = n
        .checked_mul(n.saturating_sub(1))
        .and_then(|v| (v / 2).checked_mul(steps + 3))
        .ok_or("budget: pair overflow")?;
    if pairs > MAX_PAIRS {
        return Err("budget: pairs");
    }
    Ok(pairs)
}
#[derive(Debug)]
pub struct Meter {
    start: Instant,
    wall: Duration,
    pub aggregate: usize,
    pub nodes: usize,
    pub visits: usize,
    pub build_time: Duration,
    pub force: usize,
    pub diagnostic: usize,
    pub force_time: Duration,
    pub diag_time: Duration,
    pub integration: Duration,
    pub init: Duration,
}
impl Meter {
    pub(crate) fn interrupt(&mut self) {
        self.wall = Duration::ZERO
    }
    pub fn new(wall: Duration) -> Self {
        Self {
            start: Instant::now(),
            wall: wall.min(WALL),
            aggregate: 0,
            nodes: 0,
            visits: 0,
            build_time: Duration::ZERO,
            force: 0,
            diagnostic: 0,
            force_time: Duration::ZERO,
            diag_time: Duration::ZERO,
            integration: Duration::ZERO,
            init: Duration::ZERO,
        }
    }
    pub fn elapsed(&self) -> Duration {
        self.start.elapsed()
    }
    pub fn check(&self) -> Result<()> {
        if self.elapsed() >= self.wall {
            Err("budget: wall clock")
        } else {
            Ok(())
        }
    }
    pub(crate) fn aggregate_charge(&mut self) -> Result<()> {
        self.charge(false)?;
        self.force -= 1;
        self.aggregate += 1;
        Ok(())
    }
    pub(crate) fn charge(&mut self, diag: bool) -> Result<()> {
        let total = self
            .force
            .checked_add(self.diagnostic)
            .and_then(|v| v.checked_add(self.aggregate))
            .ok_or("budget: pair overflow")?;
        if total >= MAX_PAIRS {
            return Err("budget: pairs");
        }
        if total.is_multiple_of(512) {
            self.check()?
        }
        if diag {
            self.diagnostic += 1
        } else {
            self.force += 1
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct Run {
    pub steps: usize,
    pub samples: usize,
    pub theta: Option<f64>,
}
impl Run {
    pub fn preflight(self, n: usize) -> Result<usize> {
        if n > MAX_N {
            return Err("budget: objects");
        }
        if self.steps > MAX_STEPS {
            return Err("budget: steps");
        }
        let tree = self.theta.is_some();
        if let Some(t) = self.theta
            && !(0.0..=1.0).contains(&t)
        {
            return Err("theta outside [0,1]");
        }
        let extra = if tree {
            crate::physics::tree::estimate_tree(n)?
        } else {
            0
        };
        if estimate(n)?
            .checked_add(extra)
            .ok_or("budget: allocation overflow")?
            > MAX_BYTES
        {
            return Err("budget: allocation");
        }
        let passes = ((self.steps + 1) * if tree { 2 } else { 1 })
            .checked_add(self.samples)
            .ok_or("budget: passes")?;
        let work = (n * (n.saturating_sub(1)) / 2)
            .checked_mul(passes)
            .ok_or("budget: pairs")?;
        if work > MAX_PAIRS {
            return Err("budget: pairs");
        }
        Ok(work)
    }
}
