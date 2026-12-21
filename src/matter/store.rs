use crate::{kernel::Units, math::V, matter::Table, *};
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Object {
    pub units: Units,
    pub id: u64,
    pub x: V,
    pub v: V,
    pub m: f64,
    pub radius: f64,
    pub mix: u16,
    pub birth: f64,
    pub flags: u32,
}
impl Object {
    pub fn momentum(self) -> Result<V> {
        (self.v * positive(self.m)?).check()
    }
    pub fn kinetic(self) -> Result<f64> {
        finite(0.5 * positive(self.m)? * self.v.dot(self.v))
    }
    pub fn volume(self) -> Result<f64> {
        positive(4. * std::f64::consts::PI / 3. * positive(self.radius)?.powi(3))
    }
    pub fn density(self) -> Result<f64> {
        positive(positive(self.m)? / self.volume()?)
    }
    pub fn surface_g(self) -> Result<f64> {
        positive(self.units.g() * positive(self.m)? / positive(self.radius)?.powi(2))
    }
    pub fn age(self, time: f64, units: Units) -> Result<f64> {
        if units != self.units || time < self.birth {
            return Err("invalid age input");
        }
        finite(time - self.birth)
    }
}
pub struct Store {
    units: Units,
    limit: usize,
    id: Vec<u64>,
    pub(crate) x: Vec<V>,
    pub(crate) v: Vec<V>,
    pub(crate) m: Vec<f64>,
    r: Vec<f64>,
    mix: Vec<u16>,
    birth: Vec<f64>,
    flags: Vec<u32>,
    table: Table,
}
impl Store {
    pub fn new(n: usize, units: Units, table: Table) -> Result<Self> {
        if n > kernel::MAX_N {
            return Err("budget: objects");
        }
        Ok(Self {
            units,
            limit: n,
            id: buffer(n)?,
            x: buffer(n)?,
            v: buffer(n)?,
            m: buffer(n)?,
            r: buffer(n)?,
            mix: buffer(n)?,
            birth: buffer(n)?,
            flags: buffer(n)?,
            table,
        })
    }
    pub fn units(&self) -> Units {
        self.units
    }
    pub fn count(&self) -> usize {
        self.id.len()
    }
    pub fn lengths(&self) -> [usize; 8] {
        [
            self.id.len(),
            self.x.len(),
            self.v.len(),
            self.m.len(),
            self.r.len(),
            self.mix.len(),
            self.birth.len(),
            self.flags.len(),
        ]
    }
    pub fn capacities(&self) -> [usize; 8] {
        [
            self.id.capacity(),
            self.x.capacity(),
            self.v.capacity(),
            self.m.capacity(),
            self.r.capacity(),
            self.mix.capacity(),
            self.birth.capacity(),
            self.flags.capacity(),
        ]
    }
    pub fn bytes(&self) -> usize {
        self.table.bytes()
            + self
                .capacities()
                .into_iter()
                .zip([8, 24, 24, 8, 8, 2, 8, 4])
                .map(|(n, w)| n * w)
                .sum::<usize>()
    }
    pub fn composition(&self, i: usize) -> Result<&[(u8, f64)]> {
        self.table.get(self.get(i).ok_or("index")?.mix)
    }
    pub fn get(&self, i: usize) -> Option<Object> {
        Some(Object {
            units: self.units,
            id: *self.id.get(i)?,
            x: self.x[i],
            v: self.v[i],
            m: self.m[i],
            radius: self.r[i],
            mix: self.mix[i],
            birth: self.birth[i],
            flags: self.flags[i],
        })
    }
    pub fn insert(&mut self, o: Object) -> Result<()> {
        if self.count() >= self.limit {
            return Err("capacity");
        }
        if self.units != o.units {
            return Err("unit mismatch");
        }
        if self.id.contains(&o.id) {
            return Err("duplicate id");
        }
        self.table.get(o.mix)?;
        positive(o.m)?;
        positive(o.radius)?;
        o.x.check()?;
        o.v.check()?;
        finite(o.birth)?;
        self.id.push(o.id);
        self.x.push(o.x);
        self.v.push(o.v);
        self.m.push(o.m);
        self.r.push(o.radius);
        self.mix.push(o.mix);
        self.birth.push(o.birth);
        self.flags.push(o.flags);
        Ok(())
    }
}
