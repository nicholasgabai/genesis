//! Occupied octants in breadth-first order, with tight bounding boxes.
use crate::{
    kernel::{Law, MAX_N, Meter},
    math::V,
    physics::gravity::geometry,
    *,
};
use std::time::Instant;
const DEPTH: usize = 32;
const BUCKET: usize = 8;
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Node {
    lo: V,
    hi: V,
    center: V,
    mass: f64,
    begin: usize,
    end: usize,
    first: usize,
    last: usize,
    depth: usize,
}
fn octant(p: V, c: V) -> usize {
    usize::from(p.0 >= c.0) + 2 * usize::from(p.1 >= c.1) + 4 * usize::from(p.2 >= c.2)
}
fn capacity(n: usize) -> Result<usize> {
    // Branches plus leaves <= 2N. Unary nodes own at least BUCKET+1 points per level.
    n.checked_mul(2 + DEPTH.div_ceil(BUCKET + 1))
        .ok_or("budget: nodes")
}
pub(crate) fn estimate_tree(n: usize) -> Result<usize> {
    capacity(n)?
        .checked_mul(size_of::<Node>())
        .and_then(|v| v.checked_add(n.checked_mul(2 * size_of::<usize>())?))
        .ok_or("budget: tree size")
}
// A phase-local request keeps legacy engine layout and memory receipts intact.
#[derive(Default)]
pub(crate) struct Resolution {
    pub profile: u8,
    pub trace: u64,
}
pub(crate) struct Tree {
    nodes: Vec<Node>,
    order: Vec<usize>,
    temp: Vec<usize>,
    theta: f64,
}
impl Tree {
    pub fn new(n: usize, theta: f64) -> Result<Self> {
        if n > MAX_N {
            return Err("budget: objects");
        }
        if !(0.0..=1.0).contains(&theta) {
            return Err("theta outside [0,1]");
        }
        let mut temp = buffer(n)?;
        temp.resize(n, 0);
        Ok(Self {
            nodes: buffer(capacity(n)?)?,
            order: buffer(n)?,
            temp,
            theta,
        })
    }
    pub(crate) fn evidence(&self, trace: u64, out: &mut Vec<u8>) -> Result<()> {
        use std::io::Write;
        write!(out, " {} {}", self.nodes.len(), trace).map_err(|_| "trace")?;
        for i in &self.order {
            write!(out, " {i}").map_err(|_| "trace")?;
        }
        for p in &self.nodes {
            write!(
                out,
                " {} {} {:e} {:e} {:e}",
                p.begin, p.end, p.mass, p.center.0, p.center.1
            )
            .map_err(|_| "trace")?;
        }
        Ok(())
    }
    pub fn bytes(&self) -> usize {
        self.nodes.capacity() * size_of::<Node>()
            + (self.order.capacity() + self.temp.capacity()) * size_of::<usize>()
    }
    fn build(&mut self, x: &[V], m: &[f64], b: &Meter) -> Result<()> {
        self.partition(x, m, b, 0)
    }
    fn partition(&mut self, x: &[V], m: &[f64], b: &Meter, profile: u8) -> Result<()> {
        b.check()?;
        self.nodes.clear();
        self.order.clear();
        self.order.extend(0..x.len());
        if x.is_empty() {
            return Ok(());
        }
        self.nodes.push(Node {
            end: x.len(),
            ..Node::default()
        });
        let mut k = 0;
        while k < self.nodes.len() {
            b.check()?;
            let mut node = self.nodes[k];
            let range = node.begin..node.end;
            let indices = &mut self.order[range.clone()];
            let mut lo = x[indices[0]];
            let mut hi = lo;
            for (j, &i) in indices.iter().enumerate() {
                if j % 512 == 0 {
                    b.check()?
                }
                let p = x[i];
                lo = V(lo.0.min(p.0), lo.1.min(p.1), lo.2.min(p.2));
                hi = V(hi.0.max(p.0), hi.1.max(p.1), hi.2.max(p.2));
                node.mass = positive(node.mass + m[i])?;
                node.center = (node.center + x[i] * m[i]).check()?;
            }
            node.center = (node.center * (1. / node.mass)).check()?;
            node.lo = lo;
            node.hi = hi;
            if indices.len()
                > (if profile >= 2 && x.len() <= 8 {
                    1
                } else {
                    BUCKET
                })
                && node.depth < DEPTH
                && lo != hi
            {
                let mid = V(
                    lo.0.midpoint(hi.0),
                    lo.1.midpoint(hi.1),
                    lo.2.midpoint(hi.2),
                );
                let mut counts = [0usize; 8];
                for &i in indices.iter() {
                    counts[octant(x[i], mid)] += 1
                }
                node.first = self.nodes.len();
                let mut starts = [0; 8];
                let mut offset = node.begin;
                for (idx, count) in counts.into_iter().enumerate() {
                    if count == 0 {
                        continue;
                    }
                    if self.nodes.len() == self.nodes.capacity() {
                        return Err("budget: nodes");
                    }
                    starts[idx] = offset;
                    self.nodes.push(Node {
                        begin: offset,
                        end: offset + count,
                        depth: node.depth + 1,
                        ..Node::default()
                    });
                    offset += count;
                }
                node.last = self.nodes.len();
                for &i in indices.iter() {
                    let slot = &mut starts[octant(x[i], mid)];
                    self.temp[*slot] = i;
                    *slot += 1;
                }
                indices.copy_from_slice(&self.temp[range]);
            }
            self.nodes[k] = node;
            k += 1;
        }
        for (rank, &i) in self.order.iter().enumerate() {
            self.temp[i] = rank
        }
        b.check()
    }
    pub fn solve(
        &mut self,
        x: &[V],
        m: &[f64],
        a: &mut [V],
        law: Law,
        b: &mut Meter,
        r: &mut Resolution,
    ) -> Result<()> {
        let t = Instant::now();
        let built = self.partition(x, m, b, r.profile);
        b.build_time += t.elapsed();
        built?;
        b.nodes = self.nodes.len();
        let t = Instant::now();
        let result = self.walk(x, m, a, law, b, r);
        b.force_time += t.elapsed();
        result
    }
    // Unordered leaf pairs. No member appears in two terminal cells.
    fn mutual(
        &self,
        x: &[V],
        m: &[f64],
        a: &mut [V],
        law: Law,
        b: &mut Meter,
        r: &mut Resolution,
    ) -> Result<()> {
        a.fill(V::default());
        for (i, l) in self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.first == n.last)
        {
            for (j, h) in self
                .nodes
                .iter()
                .enumerate()
                .skip(i)
                .filter(|(_, n)| n.first == n.last)
            {
                b.visits = b.visits.checked_add(1).ok_or("visits")?;
                if b.visits.is_multiple_of(512) {
                    b.check()?;
                }
                let radius = (l.hi - l.lo).norm() + (h.hi - h.lo).norm();
                let d = (l.center - h.center).norm();
                let take = i != j
                    && radius < self.theta * d
                    && 2. * law.units.g() * self.nodes[0].mass * radius
                        <= 1e-4 * (d - radius).powi(3);
                r.trace =
                    r.trace.rotate_left(7) ^ ((i as u64) << 32 | (j as u64) << 1 | u64::from(take));
                let left = &self.order[l.begin..l.end];
                let right = &self.order[h.begin..h.end];
                if take {
                    b.aggregate_charge()?;
                    let force = acceleration(l.center, h.center, h.mass, law)? * l.mass;
                    for &k in left {
                        a[k] = (a[k] + force * (1. / l.mass)).check()?;
                    }
                    for &k in right {
                        a[k] = (a[k] - force * (1. / h.mass)).check()?;
                    }
                } else {
                    for &u in left {
                        for &v in right {
                            if i == j && u >= v {
                                continue;
                            }
                            b.charge(false)?;
                            let force = acceleration(x[u], x[v], m[v], law)? * m[u];
                            a[u] = (a[u] + force * (1. / m[u])).check()?;
                            a[v] = (a[v] - force * (1. / m[v])).check()?;
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn walk(
        &mut self,
        x: &[V],
        m: &[f64],
        a: &mut [V],
        law: Law,
        b: &mut Meter,
        r: &mut Resolution,
    ) -> Result<()> {
        if r.profile != 0 && self.nodes.len() > 160 {
            return Err("budget: trace nodes");
        }
        r.trace = 0;
        if r.profile == 4 {
            return self.mutual(x, m, a, law, b, r);
        }
        let mut stack = [0usize; 1 + 7 * DEPTH];
        for (i, &p) in x.iter().enumerate() {
            let mut acc = V::default();
            let mut top = 1;
            stack[0] = 0;
            while top > 0 {
                top -= 1;
                let node = &self.nodes[stack[top]];
                b.visits = b.visits.checked_add(1).ok_or("budget: visits")?;
                if b.visits.is_multiple_of(512) {
                    b.check()?
                }
                let leaf = node.first == node.last;
                let group = if r.profile >= 2
                    && node.end - node.begin > 1
                    && !(node.begin..node.end).contains(&self.temp[i])
                {
                    let radius = (node.hi - node.lo).norm();
                    let d = (node.center - p).norm();
                    // Diameter bounds source offsets. Empirical screen only in f64.
                    radius < self.theta * d
                        && (r.profile == 2
                            || 2. * law.units.g() * self.nodes[0].mass * radius
                                <= 1e-4 * (d - radius).powi(3))
                } else {
                    false
                };
                if r.profile != 0 {
                    let code = if r.profile == 1 && !leaf {
                        let w = node.hi - node.lo;
                        !(node.begin..node.end).contains(&self.temp[i])
                            && w.0.max(w.1).max(w.2) < self.theta * (node.center - p).norm()
                    } else {
                        group
                    };
                    r.trace = r.trace.rotate_left(7)
                        ^ ((i as u64) << 32
                            | (stack[top] as u64) << 2
                            | (u64::from(code) * 2)
                            | u64::from(leaf));
                }
                if group {
                    b.aggregate_charge()?;
                    acc = (acc + acceleration(p, node.center, node.mass, law)?).check()?;
                } else if leaf {
                    for &j in &self.order[node.begin..node.end] {
                        if i != j {
                            b.charge(false)?;
                            acc = (acc + acceleration(p, x[j], m[j], law)?).check()?;
                        }
                    }
                } else {
                    let width = (node.hi - node.lo).check()?;
                    let d = finite((node.center - p).norm())?;
                    if r.profile < 2
                        && !(node.begin..node.end).contains(&self.temp[i])
                        && width.0.max(width.1).max(width.2) < self.theta * d
                    {
                        b.aggregate_charge()?;
                        acc = (acc + acceleration(p, node.center, node.mass, law)?).check()?;
                    } else {
                        for child in (node.first..node.last).rev() {
                            stack[top] = child;
                            top += 1
                        }
                    }
                }
            }
            a[i] = acc;
        }
        b.check()
    }
}
fn acceleration(p: V, q: V, m: f64, l: Law) -> Result<V> {
    let (d, _, s) = geometry(p, q, l.eps)?;
    Ok(d * positive(l.units.g() * m / positive(s * s * s)?)?)
}

impl Tree {
    pub(crate) fn locality(&mut self, s: &crate::matter::Store, b: &Meter) -> Result<&[usize]> {
        if s.count() != self.temp.len() {
            return Err("tree population");
        }
        self.build(&s.x, &s.m, b)?;
        Ok(&self.order)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::WALL;
    #[test]
    fn boundaries_mass_and_partition() {
        let mut x = Vec::new();
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    x.push(V(i as f64, j as f64, k as f64))
                }
            }
        }
        let mut m = vec![1.; 27];
        m[26] = 2.;
        let b = Meter::new(WALL);
        let mut t = Tree::new(27, 0.4).unwrap();
        t.build(&x, &m, &b).unwrap();
        let root = t.nodes[0];
        assert_eq!(root.lo, x[0]);
        assert_eq!(root.hi, x[26]);
        assert_eq!(root.mass, 28.);
        assert!((root.center - V(1., 1., 1.) * (1. / 28.)).norm() < 1e-12);
        let old = (t.nodes.clone(), t.order.clone());
        t.build(&x, &m, &b).unwrap();
        assert_eq!(old, (t.nodes.clone(), t.order.clone()));
        let mut all = Vec::new();
        for node in &t.nodes {
            assert!(node.begin < node.end);
            if node.first == node.last {
                all.extend_from_slice(&t.order[node.begin..node.end]);
            } else {
                assert_eq!(
                    node.mass,
                    t.nodes[node.first..node.last]
                        .iter()
                        .map(|c| c.mass)
                        .sum::<f64>()
                )
            }
        }
        all.sort_unstable();
        assert_eq!(all, (0..27).collect::<Vec<_>>());
    }
    #[test]
    fn concentrated_coincident_extreme() {
        let mut t = Tree::new(64, 0.8).unwrap();
        let b = Meter::new(WALL);
        let mut x = [V(1., 2., 3.); 64];
        let m = [1.; 64];
        t.build(&x, &m, &b).unwrap();
        assert_eq!(t.nodes.len(), 1);
        for (i, p) in x.iter_mut().enumerate() {
            p.0 = 2f64.powi(-(i as i32) * 3)
        }
        t.build(&x, &m, &b).unwrap();
        assert_eq!(t.nodes.last().unwrap().depth, DEPTH);
        x[0].0 = 1e100;
        x[1].0 = -1e100;
        t.build(&x, &m, &b).unwrap();
        assert_eq!(t.nodes[0].lo.0, -1e100);
        assert!(estimate_tree(usize::MAX).is_err());
        assert!(
            t.build(&x, &m, &Meter::new(std::time::Duration::ZERO))
                .is_err()
        );
    }
}
