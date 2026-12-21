use crate::{
    Result,
    kernel::{MAX_BYTES, WALL},
};
use std::time::{Duration, Instant};
pub const N_MAX: usize = 65536;
pub const DFT_MAX: usize = 1024;
pub const ACTIVE: usize = 48;
pub const COEFF_MAX: usize = ACTIVE * N_MAX;
pub const RECORDS: usize = 64;
pub const SCRATCH: usize = 16 << 20;
pub const WORK: usize = 100_000_000;
#[derive(Clone, Copy, Default, Debug)]
pub struct Costs {
    pub dft: usize,
    pub fft: usize,
    pub comparisons: usize,
    pub work: usize,
}
pub struct Meter {
    start: Instant,
    wall: Duration,
    limit: usize,
    cost: Costs,
}
impl Default for Meter {
    fn default() -> Self {
        Self::new(WORK, WALL)
    }
}
impl Meter {
    pub fn new(limit: usize, wall: Duration) -> Self {
        Self {
            start: Instant::now(),
            wall: wall.min(WALL),
            limit: limit.min(WORK),
            cost: Costs::default(),
        }
    }
    pub(crate) fn restrict(&mut self, allowance: usize) -> Result<usize> {
        let old = self.limit;
        self.limit = old.min(
            self.cost
                .work
                .checked_add(allowance)
                .ok_or("budget: reservation")?,
        );
        Ok(old)
    }
    pub(crate) fn restore(&mut self, previous: usize) {
        self.limit = previous
    }
    pub fn cancel(&mut self) {
        self.wall = Duration::ZERO
    }
    pub fn costs(&self) -> Costs {
        self.cost
    }
    pub fn check(&self) -> Result<()> {
        if self.start.elapsed() >= self.wall {
            return Err("budget: deadline");
        }
        Ok(())
    }
    pub(super) fn charge(
        &mut self,
        dft: usize,
        fft: usize,
        comparisons: usize,
        other: usize,
    ) -> Result<()> {
        self.check()?;
        let add = |a: usize, b| a.checked_add(b).ok_or("budget: count overflow");
        let c = self.cost;
        let next = Costs {
            dft: add(c.dft, dft)?,
            fft: add(c.fft, fft)?,
            comparisons: add(c.comparisons, comparisons)?,
            work: add(add(add(add(c.work, dft)?, fft)?, comparisons)?, other)?,
        };
        if next.dft > 8_388_608
            || next.fft > 32_000_000
            || next.comparisons > 65536
            || next.work > self.limit
        {
            return Err("budget: spectral work");
        }
        self.cost = next;
        Ok(())
    }
}
pub(super) fn allocation(bytes: usize, scratch: usize, coeff: usize) -> Result<()> {
    if coeff > COEFF_MAX
        || scratch > SCRATCH
        || bytes.checked_add(scratch).is_none_or(|x| x > MAX_BYTES)
    {
        return Err("budget: allocation");
    }
    Ok(())
}
#[test]
fn independent_and_joint_limits() {
    for counts in [
        (8388609, 0, 0, 0),
        (0, 32000001, 0, 0),
        (0, 0, 65537, 0),
        (8000000, 32000000, 1, 60000000),
        (1, 1, 0, usize::MAX),
    ] {
        let mut m = Meter::default();
        assert!(m.charge(counts.0, counts.1, counts.2, counts.3).is_err());
        assert_eq!(m.costs().work, 0)
    }
    assert!(allocation(MAX_BYTES, 1, 0).is_err());
    assert!(allocation(0, SCRATCH + 1, 0).is_err());
    assert!(allocation(0, 0, COEFF_MAX + 1).is_err());
    assert!(allocation(usize::MAX, 1, 0).is_err());
}
impl Meter {
    pub fn charge_samples(&mut self, samples: usize) -> Result<()> {
        self.charge(0, 0, 0, samples)
    }
}
