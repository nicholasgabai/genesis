use super::*;
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub i: usize,
    pub j: usize,
    pub score: f64,
    pub complement: f64,
    pub distance: f64,
    pub fresh: bool,
}
impl Edge {
    pub fn inside(&self, mask: u32) -> bool {
        mask & (1 << self.i) != 0 && mask & (1 << self.j) != 0
    }
}
pub(super) fn support(data: &[f64]) -> u32 {
    data.iter()
        .enumerate()
        .fold(0, |v, (i, x)| v | ((x.abs() > 1e-10) as u32) << i)
}
pub(super) fn complement(a: u32, b: u32) -> f64 {
    (a ^ b).count_ones() as f64 / (a | b).count_ones().max(1) as f64
}
pub(super) fn members(mask: u32) -> impl Iterator<Item = usize> {
    (0..MAX).filter(move |i| mask & (1 << i) != 0)
}
pub(super) fn components(mask: u32, edges: &[Edge]) -> Result<Vec<u32>> {
    let mut groups = buffer(MAX)?;
    groups.extend(members(mask).map(|i| 1u32 << i));
    for edge in edges {
        let a = groups
            .iter()
            .position(|m| m & (1 << edge.i) != 0)
            .ok_or("missing vertex")?;
        let b = groups
            .iter()
            .position(|m| m & (1 << edge.j) != 0)
            .ok_or("missing vertex")?;
        if a != b {
            let merged = groups[a] | groups[b];
            groups[a] = merged;
            groups.remove(b);
        }
    }
    Ok(groups)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Cluster {
    pub owner: EnvId,
    pub id: usize,
    pub rev: usize,
    pub mask: u32,
    pub age: usize,
}
pub(super) struct History {
    pub live: Vec<Cluster>,
    pub formed: usize,
    pub dissolved: usize,
    pub changes: usize,
}
impl History {
    pub fn new() -> Result<Self> {
        Ok(Self {
            live: buffer(MAX)?,
            formed: 0,
            dissolved: 0,
            changes: 0,
        })
    }
    pub fn resolve(&self, c: Cluster) -> Result<()> {
        if !self.live.contains(&c) {
            return Err("foreign or stale cluster");
        }
        Ok(())
    }
    pub fn update(&mut self, owner: EnvId, groups: &[u32], log: &mut String) -> Result<()> {
        if groups.len() > MAX || self.live.iter().any(|c| c.owner != owner) {
            return Err("cluster scope");
        }
        let mut next = buffer(MAX)?;
        let mut used = 0u32;
        for &mask in groups {
            if mask == 0 || mask >> MAX != 0 || next.iter().any(|c: &Cluster| c.mask == mask) {
                return Err("invalid membership");
            }
            let matched = self
                .live
                .iter()
                .enumerate()
                .filter(|(i, c)| used & (1 << i) == 0 && c.mask & mask != 0)
                .max_by_key(|(_, c)| ((c.mask & mask).count_ones(), std::cmp::Reverse(c.id)));
            let c = if let Some((i, old)) = matched {
                used |= 1 << i;
                self.changes += (old.mask ^ mask).count_ones() as usize;
                Cluster {
                    mask,
                    age: old.age + 1,
                    rev: old.rev + 1,
                    ..*old
                }
            } else {
                self.formed += 1;
                Cluster {
                    owner,
                    id: self.formed,
                    rev: 1,
                    mask,
                    age: 1,
                }
            };
            writeln!(log, "cluster {} {} {mask} age={}", c.id, c.rev, c.age).unwrap();
            next.push(c)
        }
        for (i, c) in self.live.iter().enumerate() {
            if used & (1 << i) == 0 {
                self.dissolved += 1;
                writeln!(log, "dissolve {} {}", c.id, c.rev).unwrap()
            }
        }
        self.live = next;
        Ok(())
    }
}
pub(super) fn payload(e: &Engine, i: usize) -> Result<Handle> {
    let l = e.links.get(i).ok_or("member")?;
    let h = l.payload.ok_or("payload")?;
    if l.env != e.env || e.lab.get(h)?.key() != Dataset(i as u64, 1) {
        return Err("member identity");
    }
    Ok(h)
}
impl Book {
    pub(super) fn graph(&mut self, e: &mut Engine, epoch: usize) -> Result<Vec<Edge>> {
        let begin = e.work();
        e.charge(4 * N * 33 + MAX * MAX + QUEUE * MAX)?;
        e.m.traversal += N * 33;
        let order = e.w.order()?;
        let mut ids = buffer(MAX)?;
        let mut mask = 0;
        let mut rank = [0; N];
        for (i, a) in order.into_iter().enumerate() {
            rank[a] = i
        }
        let mut supports = [0; MAX];
        for x in &e.links {
            x.validate(&e.lab, &e.w, if x.physical.is_some() { epoch } else { 1 })?;
            if let Some(h) = x.payload {
                ids.push(x.id);
                mask |= 1 << x.id;
                supports[x.id] = support(e.lab.get(h)?.samples());
                if x.physical.is_some() || !matches!(self.policy, "midpoint" | "detached") {
                    self.positions[x.id] = e.w.object(x.anchor)?.x
                }
            }
        }
        ids.sort_unstable_by_key(|&i| {
            if self.policy == "typed" {
                (0, self.labels[i])
            } else if matches!(self.policy, "detached" | "complement") {
                (supports[i] as usize, self.labels[i])
            } else {
                (rank[e.links[i].anchor], self.labels[i])
            }
        });
        let mut edges = buffer(QUEUE)?;
        for (pos, &a) in ids.iter().enumerate() {
            for &b in ids.iter().skip(pos + 1).take(3) {
                if e.m.candidates >= e.limits.candidates.min(QUEUE * EPOCHS) {
                    return Err("budget: candidates");
                }
                e.charge(32 + 2 * N)?;
                e.m.candidates += 1;
                let (i, j) = (a.min(b), a.max(b));
                if let Err(why) = e
                    .lab
                    .eligible(payload(e, i)?, payload(e, j)?, Operation::Add)
                {
                    e.m.rejected += 1;
                    e.m.encounters += 1;
                    writeln!(e.log, "pair {epoch} {i} {j} 0 reject {why}").unwrap();
                    continue;
                }
                let mut d = (self.positions[i] - self.positions[j]).norm();
                if self.policy == "shared" {
                    e.charge(
                        (self.anchors[i].count_ones() * self.anchors[j].count_ones()) as usize,
                    )?;
                    d = f64::INFINITY;
                    for u in members(self.anchors[i]) {
                        for v in members(self.anchors[j]) {
                            d = d.min((self.positions[u] - self.positions[v]).norm())
                        }
                    }
                }
                let c = complement(supports[i], supports[j]);
                let score = match self.policy {
                    "typed" => 1.,
                    "radius" => 1. / (1. + d),
                    "complement" | "detached" => c,
                    _ => 0.5 * (c + 1. / (1. + d)),
                };
                if !matches!(self.policy, "typed" | "complement" | "detached") && d > 1.2 {
                    continue;
                }
                let fresh = !e.seen[i][j];
                if !fresh {
                    e.m.duplicates += 1
                }
                edges.push(Edge {
                    i,
                    j,
                    score,
                    complement: c,
                    distance: d,
                    fresh,
                });
            }
        }
        edges.sort_unstable_by(|x, y| {
            y.score.total_cmp(&x.score).then(
                (self.labels[x.i], self.labels[x.j]).cmp(&(self.labels[y.i], self.labels[y.j])),
            )
        });
        if e.log.starts_with("GENESIS3 ") {
            write!(e.log, "graph {epoch} {mask}").unwrap();
            for a in &edges {
                write!(e.log, " {}-{}", a.i, a.j).unwrap()
            }
            e.log.push('\n');
        }
        let groups = components(mask, &edges)?;
        self.history.update(e.env, &groups, &mut e.log)?;
        self.build += e.work() - begin;
        Ok(edges)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn revision_fragmentation_overlap() {
        let owner = || {
            Lab::new(16, Meter::default())
                .unwrap()
                .intern(Environment::classical(crate::kernel::Units::Normalized))
                .unwrap()
        };
        let a = owner();
        let b = owner();
        let mut h = History::new().unwrap();
        let mut log = String::new();
        h.update(a, &[7], &mut log).unwrap();
        let old = h.live[0];
        assert!(h.resolve(Cluster { owner: b, ..old }).is_err());
        h.update(a, &[15], &mut log).unwrap();
        assert!(h.resolve(old).is_err());
        h.update(a, &[3, 12], &mut log).unwrap();
        assert_eq!(h.live.len(), 2);
        h.update(a, &[3, 6], &mut log).unwrap();
        assert!(h.update(a, &[3, 3], &mut log).is_err());
        h.update(a, &[], &mut log).unwrap();
        assert_eq!(h.formed, h.dissolved);
        h.update(a, &[7], &mut log).unwrap();
        assert_ne!(old.id, h.live[0].id);
    }
    #[test]
    fn disconnected() {
        assert_eq!(components(7, &[]).unwrap(), vec![1, 2, 4]);
        assert_eq!(complement(1, 1), 0.);
        assert_eq!(complement(1, 2), 1.);
    }
}
