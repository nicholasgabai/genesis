//! chem1. Synthetic, isothermal closed batch.
use crate::{Result, knowledge::Budget};
use std::time::Instant;
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MolPerL(pub f64);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PerSecond(pub f64);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seconds(pub f64);
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kelvin(pub f64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    X,
    Y,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirstOrder {
    pub reactant: Species,
    pub product: Species,
    pub rate: PerSecond,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Batch {
    pub initial: [MolPerL; 2],
    pub reactions: [FirstOrder; 2],
    pub temperature: Kelvin,
    pub duration: Seconds,
    pub steps: usize,
}
const FORMULA: [[i16; 4]; 2] = [[2, 6, 1, 0]; 2];
const S: [[i16; 2]; 2] = [[-1, 1], [1, -1]];
fn balance(a: [[i16; 4]; 2], s: [[i16; 2]; 2]) -> Result<()> {
    for (element, _) in a[0].iter().enumerate() {
        for (reaction, _) in s[0].iter().enumerate() {
            let mut net = 0i64;
            for j in 0..2 {
                net += i64::from(a[j][element]) * i64::from(s[j][reaction]);
            }
            if net != 0 {
                return Err("element or charge");
            }
        }
    }
    Ok(())
}
#[derive(Debug, PartialEq)]
pub struct Outcome {
    pub state: [MolPerL; 2],
    pub error: f64,
    pub drift: f64,
    pub work: usize,
}
#[derive(Default)]
pub struct Times {
    pub setup: u128,
    pub evolution: u128,
    pub reference: u128,
}
impl Batch {
    pub fn pair(initial: [MolPerL; 2], rates: [PerSecond; 2], steps: usize) -> Self {
        use Species::*;
        Self {
            initial,
            reactions: [
                FirstOrder {
                    reactant: X,
                    product: Y,
                    rate: rates[0],
                },
                FirstOrder {
                    reactant: Y,
                    product: X,
                    rate: rates[1],
                },
            ],
            temperature: Kelvin(298.15),
            duration: Seconds(1.),
            steps,
        }
    }
    pub fn evolve(&self, b: &mut Budget) -> Result<(Outcome, Times)> {
        let t = Instant::now();
        let before = b.remaining();
        b.charge(16)?;
        balance(FORMULA, S)?;
        let [f, r] = self.reactions;
        let (kf, kr) = (f.rate.0, r.rate.0);
        if (f.reactant, f.product) != (Species::X, Species::Y)
            || (r.reactant, r.product) != (Species::Y, Species::X)
        {
            return Err("roles");
        }
        if self.temperature != Kelvin(298.15) || !(0.125..=2.).contains(&self.duration.0) {
            return Err("environment");
        }
        if !(1..=4096).contains(&self.steps) || ![kf, kr].iter().all(|k| (0.125..=1.).contains(k)) {
            return Err("rate or steps");
        }
        let [mut a, mut y] = self.initial.map(|x| if x.0 == 0. { 0. } else { x.0 });
        if ![a, y]
            .into_iter()
            .all(|v| v == 0. || (1e-9..=1.).contains(&v))
        {
            return Err("initial");
        }
        let total = a + y;
        let first = a;
        let lambda = kf + kr;
        let h = self.duration.0 / self.steps as f64;
        if h * lambda > 1. {
            return Err("stability");
        }
        let setup = t.elapsed().as_nanos();
        let t = Instant::now();
        let mut drift = 0f64;
        for _ in 0..self.steps {
            b.charge(1)?;
            let flux = f64::from(S[1][0]) * kf * a + f64::from(S[1][1]) * kr * y;
            let delta = h * flux;
            a -= delta;
            y += delta;
            drift = drift.max((a + y - total).abs());
            if !a.is_finite() || !y.is_finite() || a < 0. || y < 0. || drift > 2e-12 {
                return Err("invalid candidate");
            }
        }
        let evolution = t.elapsed().as_nanos();
        let t = Instant::now();
        b.charge(8)?;
        let eq = total * kr / lambda;
        let expected = eq + (first - eq) * (-lambda * self.duration.0).exp();
        let error = (a - expected).abs().max((y - (total - expected)).abs());
        if !error.is_finite()
            || error > total * self.steps as f64 * (h * lambda).powi(2) / 2. + 2e-12
        {
            return Err("reference");
        }
        b.charge(0)?;
        Ok((
            Outcome {
                state: [MolPerL(a), MolPerL(y)],
                error,
                drift,
                work: before - b.remaining(),
            },
            Times {
                setup,
                evolution,
                reference: t.elapsed().as_nanos(),
            },
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::WALL;
    fn sample() -> Batch {
        Batch::pair([MolPerL(1.), MolPerL(-0.)], [PerSecond(0.5); 2], 64)
    }
    #[test]
    fn mutations() {
        for i in 0..4 {
            let mut a = FORMULA;
            a[0][i] += 1;
            assert!(balance(a, S).is_err())
        }
        let mut wrong = S;
        wrong[1][0] = 2;
        assert!(balance(FORMULA, wrong).is_err());
        let deny = |x: Batch| assert!(x.evolve(&mut Budget::new(5000, WALL)).is_err());
        for v in [-1., 1e-30, 1.01, f64::NAN, f64::INFINITY] {
            let mut x = sample();
            x.initial[0] = MolPerL(v);
            deny(x);
            let mut x = sample();
            x.reactions[0].rate = PerSecond(v);
            deny(x);
            let mut x = sample();
            x.temperature = Kelvin(v);
            deny(x);
            let mut x = sample();
            x.duration = Seconds(0.);
            deny(x);
        }
        for steps in [0, 4097, usize::MAX] {
            let mut x = sample();
            x.steps = steps;
            deny(x)
        }
        let mut x = sample();
        x.reactions.swap(0, 1);
        deny(x);
        let mut x = sample();
        x.steps = 1;
        x.duration = Seconds(2.);
        deny(x);
    }
    #[test]
    fn ledger_and_rollback() {
        let x = sample();
        let mut b = Budget::new(175, WALL);
        let saved = x.evolve(&mut b).unwrap().0;
        assert_eq!(x.evolve(&mut b).err(), Some("budget: work"));
        assert_eq!(b.remaining(), 7);
        b.cancel();
        assert_eq!(x.evolve(&mut b).err(), Some("budget: deadline"));
        assert_eq!(saved, x.evolve(&mut Budget::new(88, WALL)).unwrap().0);
        assert_eq!(x.initial, sample().initial);
    }
    #[test]
    fn fixed_and_boundary() {
        let mut b = Budget::new(50000, WALL);
        let mut x = sample();
        x.steps = 1;
        assert_eq!(x.evolve(&mut b).unwrap().0.state, [MolPerL(0.5); 2]);
        for v in [0., 1e-9, 1.] {
            x.initial = [MolPerL(v); 2];
            x.steps = 4096;
            assert_eq!(x.evolve(&mut b).unwrap().0.state, x.initial)
        }
    }
}
