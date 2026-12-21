use super::*;
use crate::{
    math::V,
    matter::Store,
    physics::{Scratch, Stats, measure},
    *,
};
use std::time::Instant;
pub struct Universe {
    s: Store,
    l: Law,
    work: Scratch,
    b: Meter,
    time: f64,
    done: usize,
    limit: usize,
}
impl Universe {
    pub(crate) fn interrupt(&mut self) {
        self.b.interrupt()
    }
    pub fn new(s: Store, l: Law, limit: usize, b: Meter) -> Result<Self> {
        Self::configured(
            s,
            l,
            Run {
                steps: limit,
                samples: 2,
                theta: None,
            },
            b,
        )
    }
    pub fn configured(s: Store, l: Law, run: Run, mut b: Meter) -> Result<Self> {
        let limit = run.steps;
        l.validate()?;
        if l.units != s.units() {
            return Err("unit mismatch");
        }
        run.preflight(s.count())?;
        b.check()?;
        let mut work = Scratch::new(s.count(), run.theta)?;
        if s.bytes() + work.bytes() > MAX_BYTES {
            return Err("budget: allocation");
        }
        b.init = b.elapsed();
        work.initial(&s, l, &mut b)?;
        Ok(Self {
            s,
            l,
            work,
            b,
            time: 0.,
            done: 0,
            limit,
        })
    }
    pub fn state(&self) -> &Store {
        &self.s
    }
    pub fn meter(&self) -> &Meter {
        &self.b
    }
    pub fn acceleration(&self) -> &[V] {
        &self.work.a
    }
    pub fn scratch_capacity(&self) -> [usize; 5] {
        self.work.capacities()
    }
    pub fn bytes(&self) -> usize {
        self.s.bytes() + self.work.bytes()
    }
    pub fn time(&self) -> f64 {
        self.time
    }
    pub fn steps(&self) -> usize {
        self.done
    }
    pub fn stats(&mut self) -> Result<Stats> {
        let start = Instant::now();
        let r = measure(&self.s, self.l, &mut self.work.nearest, &mut self.b);
        self.b.diag_time += start.elapsed();
        r
    }
    pub fn step(&mut self) -> Result<()> {
        if self.done >= self.limit {
            return Err("budget: steps");
        }
        self.b.check()?;
        let t = finite(self.time + self.l.dt)?;
        if t <= self.time {
            return Err("time resolution");
        }
        let start = Instant::now();
        let before = self.b.force_time + self.b.build_time;
        let r = self.work.advance(&mut self.s, self.l, &mut self.b);
        self.b.integration += start
            .elapsed()
            .saturating_sub(self.b.force_time + self.b.build_time - before);
        r?;
        self.done += 1;
        self.time = t;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn interrupted_step() {
        let mut u = crate::experiments::create(
            "uniform",
            4,
            1,
            2,
            Law {
                units: Units::Normalized,
                eps: 0.01,
                dt: 0.001,
            },
            WALL,
        )
        .unwrap();
        let snapshot = |u: &Universe| {
            (
                u.s.x.clone(),
                u.s.v.clone(),
                u.work.a.clone(),
                u.time,
                u.done,
            )
        };
        let before = snapshot(&u);
        u.b.force = MAX_PAIRS - 2;
        assert_eq!(u.step(), Err("budget: pairs"));
        assert_eq!(u.b.force, MAX_PAIRS);
        assert_eq!(snapshot(&u), before);
    }

    #[test]
    fn expired_clock_preserves_state() {
        let mut u = crate::experiments::create(
            "cold",
            10,
            1,
            2,
            Law {
                units: Units::Normalized,
                eps: 0.01,
                dt: 0.001,
            },
            WALL,
        )
        .unwrap();
        u.step().unwrap();
        let before = (
            u.s.x.clone(),
            u.s.v.clone(),
            u.work.a.clone(),
            u.time,
            u.done,
        );
        u.b = Meter::new(std::time::Duration::ZERO);
        assert_eq!(u.step(), Err("budget: wall clock"));
        assert_eq!((u.s.x, u.s.v, u.work.a, u.time, u.done), before);
    }
}
#[cfg(test)]
#[test]
fn tree_rollback() {
    let mut u = crate::experiments::configured(
        "uniform",
        100,
        42,
        Run {
            steps: 1,
            samples: 2,
            theta: Some(0.8),
        },
        Law {
            units: Units::Normalized,
            dt: 0.001,
            eps: 0.01,
        },
        WALL,
    )
    .unwrap();
    let before = (u.s.x.clone(), u.s.v.clone(), u.work.a.clone());
    u.b.force = MAX_PAIRS - u.b.aggregate - 10;
    assert_eq!(u.step(), Err("budget: pairs"));
    assert_eq!(u.b.force + u.b.aggregate, MAX_PAIRS);
    assert_eq!(u.time, 0.);
    assert_eq!(u.done, 0);
    assert_eq!(before, (u.s.x, u.s.v, u.work.a));
}
