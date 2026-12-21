use crate::physics::tree::{Resolution, Tree};
use crate::{
    kernel::{Law, Meter},
    math::V,
    matter::Store,
    physics::gravity::forces,
    *,
};
pub(crate) struct Scratch {
    pub(crate) tree: Option<Tree>,
    pub a: Vec<V>,
    next: Vec<V>,
    x: Vec<V>,
    v: Vec<V>,
    pub nearest: Vec<f64>,
}
impl Scratch {
    pub fn new(n: usize, theta: Option<f64>) -> Result<Self> {
        let vec = || -> Result<Vec<V>> {
            let mut b = buffer(n)?;
            b.resize(n, V::default());
            Ok(b)
        };
        let mut nearest = buffer(n)?;
        nearest.resize(n, 0.);
        Ok(Self {
            tree: theta.map(|t| Tree::new(n, t)).transpose()?,
            a: vec()?,
            next: vec()?,
            x: vec()?,
            v: vec()?,
            nearest,
        })
    }
    pub fn capacities(&self) -> [usize; 5] {
        [
            self.a.capacity(),
            self.next.capacity(),
            self.x.capacity(),
            self.v.capacity(),
            self.nearest.capacity(),
        ]
    }
    pub fn bytes(&self) -> usize {
        let c = self.capacities();
        c[..4].iter().sum::<usize>() * 24 + c[4] * 8 + self.tree.as_ref().map_or(0, Tree::bytes)
    }
    pub fn initial(&mut self, s: &Store, l: Law, b: &mut Meter) -> Result<()> {
        self.initial_with(s, l, b, &mut Resolution::default())
    }
    pub(crate) fn initial_with(
        &mut self,
        s: &Store,
        l: Law,
        b: &mut Meter,
        r: &mut Resolution,
    ) -> Result<()> {
        match &mut self.tree {
            Some(tree) => tree.solve(&s.x, &s.m, &mut self.a, l, b, r),
            None => forces(&s.x, &s.m, &mut self.a, l, b),
        }
    }
    pub fn advance(&mut self, s: &mut Store, l: Law, b: &mut Meter) -> Result<()> {
        self.advance_with(s, l, b, &mut Resolution::default())
    }
    pub(crate) fn advance_with(
        &mut self,
        s: &mut Store,
        l: Law,
        b: &mut Meter,
        r: &mut Resolution,
    ) -> Result<()> {
        let h = l.dt * 0.5;
        for i in 0..s.count() {
            if i % 512 == 0 {
                b.check()?
            }
            self.v[i] = (s.v[i] + self.a[i] * h).check()?;
            self.x[i] = (s.x[i] + self.v[i] * l.dt).check()?;
        }
        match &mut self.tree {
            Some(tree) => tree.solve(&self.x, &s.m, &mut self.next, l, b, r),
            None => forces(&self.x, &s.m, &mut self.next, l, b),
        }?;
        for i in 0..s.count() {
            self.v[i] = (self.v[i] + self.next[i] * h).check()?
        }
        b.check()?;
        std::mem::swap(&mut self.x, &mut s.x);
        std::mem::swap(&mut self.v, &mut s.v);
        std::mem::swap(&mut self.a, &mut self.next);
        Ok(())
    }
}
