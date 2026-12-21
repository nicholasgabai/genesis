use super::*;
use crate::kernel::Meter;
use crate::{
    kernel::*,
    matter::*,
    physics::{Stats, diagnostics, tree::Tree},
};
pub(super) struct World {
    live: Option<Universe>,
    free: Option<Store>,
    meter: Meter,
    tree: Tree,
    scale: f64,
}
const LAW: Law = Law {
    units: Units::Normalized,
    eps: 0.2,
    dt: 0.05,
};
impl World {
    pub fn new(random: &mut Streams, arm: &str, start: Instant) -> Result<Self> {
        let sub = if arm.starts_with("g4-") { 4 } else { 1 };
        let scale = if arm == "gravity" || arm.starts_with("g4-gravity-") {
            2.
        } else {
            1.
        };
        let mut table = Table::new()?;
        let mix = table.intern(&[(1, 1.)])?;
        let mut s = Store::new(N, LAW.units, table)?;
        for i in 0..N {
            s.insert(Object {
                units: LAW.units,
                id: i as u64,
                x: random.vector(0),
                v: random.vector(1) * (0.25 / scale),
                m: 1. / N as f64,
                radius: 0.01,
                mix,
                birth: 0.,
                flags: 0,
            })?;
        }
        let wall = WALL.saturating_sub(start.elapsed());
        let (live, free) = if arm == "inertial" {
            (None, Some(s))
        } else {
            (
                Some(Universe::new(
                    s,
                    Law {
                        dt: LAW.dt * scale / sub as f64,
                        ..LAW
                    },
                    EPOCHS * sub,
                    Meter::new(wall),
                )?),
                None,
            )
        };
        Ok(Self {
            live,
            free,
            meter: Meter::new(WALL.saturating_sub(start.elapsed())),
            tree: Tree::new(N, 0.)?,
            scale,
        })
    }
    pub fn counts(&self) -> (usize, usize) {
        let m = self
            .live
            .as_ref()
            .map(Universe::meter)
            .unwrap_or(&self.meter);
        (m.force, m.diagnostic)
    }
    pub fn bytes(&self) -> usize {
        self.tree.bytes()
            + self.live.as_ref().map_or(0, Universe::bytes)
            + self.free.as_ref().map_or(0, Store::bytes)
    }
    pub fn stats(&mut self) -> Result<Stats> {
        if let Some(u) = &mut self.live {
            return u.stats();
        }
        diagnostics(
            self.free.as_ref().ok_or("missing store")?,
            LAW,
            &mut [0.; N],
            &mut self.meter,
            false,
        )
    }
    pub fn object(&self, i: usize) -> Result<Object> {
        let mut o = self
            .live
            .as_ref()
            .map(Universe::state)
            .or(self.free.as_ref())
            .and_then(|s| s.get(i))
            .ok_or("missing physical reference")?;
        o.v = o.v * self.scale;
        Ok(o)
    }
    pub fn advance(&mut self, cancel: bool) -> Result<()> {
        if let Some(u) = &mut self.live {
            if cancel {
                u.interrupt()
            }
            u.step()?
        } else {
            let s = self.free.as_mut().ok_or("store")?;
            let mut next = [V::default(); N];
            for (i, x) in next.iter_mut().enumerate() {
                *x = (s.x[i] + s.v[i] * LAW.dt).check()?
            }
            if cancel {
                return Err("cancelled");
            }
            self.meter.check()?;
            s.x.copy_from_slice(&next)
        }
        Ok(())
    }
    pub fn order(&mut self) -> Result<[usize; N]> {
        let s = self
            .live
            .as_ref()
            .map(Universe::state)
            .or(self.free.as_ref())
            .ok_or("store")?;
        self.tree
            .locality(s, &self.meter)?
            .try_into()
            .map_err(|_| "order")
    }
    pub fn derive(
        &self,
        i: usize,
        lab: &mut Lab,
        env: EnvId,
        b: &mut knowledge::Budget,
    ) -> Result<knowledge::State> {
        use knowledge::{Field::*, Value::*};
        let o = self.object(i)?;
        let mut s = knowledge::State::new(o.id, o.units);
        s.put(Mass, Scalar(o.m))?;
        s.put(Velocity, Vector(o.v))?;
        let rule = lab
            .registry
            .resolve(&s, env, knowledge::Mode::Cached, b)?
            .iter()
            .find(|e| e.output == Momentum)
            .ok_or("no momentum")?;
        let p = lab
            .registry
            .execute(rule.key, &s, env)?
            .map_err(|_| "unsupported")?;
        if p != Vector(o.momentum()?) {
            return Err("momentum disagreement");
        }
        s.put(Momentum, p)?;
        Ok(s)
    }
}
