use super::super::laws::{Data, Dim};
use super::*;
const MAX: usize = 384;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Node {
    op: u8,
    l: usize,
    r: usize,
    dim: Option<Dim>,
    size: usize,
}
struct Graph(Vec<Node>);
impl Graph {
    fn add(&mut self, mut op: u8, mut l: usize, mut r: usize) -> Result<usize> {
        if matches!(op, 6 | 8) && l > r {
            std::mem::swap(&mut l, &mut r)
        }
        if op == 8 && l == r && l < 2 {
            return Ok(3 + 3 * l);
        }
        if op == 8 && (l == 2 || r == 2) {
            return Ok(if l == 2 { r } else { l });
        }
        if op == 9 && r == 2 {
            return Ok(l);
        }
        if l == 2 && r == 2 && matches!(op, 6 | 7) {
            op += 4;
            l = 0;
            r = 0;
        }
        let (a, b) = (self.0[l], self.0[r]);
        let zero = [0; 3];
        let dim = match (op, a.dim, b.dim) {
            (10 | 11, _, _) => Some(zero),
            (3, Some(x), _) => Some(x.map(|v| v * 2)),
            (4, Some(x), _) if x.iter().all(|v| v % 2 == 0) => Some(x.map(|v| v / 2)),
            (5, Some(x), _) if x == zero => Some(zero),
            (6 | 7, Some(x), Some(y)) if x == y => Some(x),
            (8 | 9, Some(x), Some(y)) => Some(std::array::from_fn(|j| {
                if op == 8 { x[j] + y[j] } else { x[j] - y[j] }
            })),
            _ => None,
        };
        let size = match op {
            3..=5 => 1 + a.size,
            6..=9 => 1 + a.size + b.size,
            _ => 1,
        };
        let node = Node {
            op,
            l,
            r,
            dim,
            size,
        };
        if let Some(i) = self.0.iter().position(|&v| v == node) {
            return Ok(i);
        }
        if self.0.len() >= MAX || size > 8 {
            return Err("grammar limit");
        }
        self.0.push(node);
        Ok(self.0.len() - 1)
    }
    fn new(x: Dim, y: Dim) -> Result<Self> {
        let mut a = Self(buffer(MAX)?);
        for (j, d) in [x, y, [0; 3]].into_iter().enumerate() {
            a.0.push(Node {
                op: j as u8,
                l: 0,
                r: 0,
                dim: Some(d),
                size: 1,
            })
        }
        for i in 0..2 {
            for op in 3..=5 {
                a.add(op, i, 0)?;
            }
        }
        for op in 6..=9 {
            for i in 0..3 {
                for j in 0..3 {
                    a.add(op, i, j)?;
                }
            }
        }
        let n = a.0.len();
        for i in 3..n {
            for j in 0..2 {
                for op in [6, 8, 9] {
                    a.add(op, i, j)?;
                }
            }
            a.add(5, i, 0)?;
            if matches!(a.0[i].op, 6 | 10) {
                for j in i..n {
                    if matches!(a.0[j].op, 6 | 10) {
                        a.add(8, i, j)?;
                    }
                }
            }
        }
        Ok(a)
    }
    fn eval(&self, id: usize, raw: &Data, values: &[[f64; 7]; MAX]) -> [f64; 7] {
        let Node { op, l, r, .. } = self.0[id];
        std::array::from_fn(|j| {
            let a = values[l][j];
            let b = values[r][j];
            match op {
                0 | 1 => raw[j][op as usize],
                2 => 1.,
                3 => a * a,
                4 if a >= 0. => a.sqrt(),
                5 => a.sin(),
                6 => a + b,
                7 => a - b,
                8 => a * b,
                9 if b.abs() > 1e-10 => a / b,
                10 => 2.,
                11 => 0.,
                _ => f64::NAN,
            }
        })
    }
}
#[test]
fn exclusions() -> Result<()> {
    let mut g = Graph::new([0; 3], [0; 3])?;
    assert!(g.0.len() <= MAX);
    let n = g.add(9, 0, 0)?;
    assert_ne!(n, 2);
    assert!(g.eval(n, &[[0.; 3]; 7], &[[0.; 7]; MAX])[0].is_nan());
    assert_eq!(g.add(8, 0, 2)?, 0);
    assert_eq!(g.add(6, 0, 1)?, g.add(6, 1, 0)?);
    assert_eq!(Graph::new([0, 1, 0], [0; 3])?.0[4].dim, None);
    Ok(())
}
#[path = "journal.rs"]
pub(super) mod journal;
// S19 uses the existing graph. Only normalized readouts enter the worker.
pub(super) fn relationship(raw: &[u8]) -> Result<()> {
    root(150000, |lease, _, out| {
        let mut g = Graph::new([0; 3], [0; 3])?;
        let xy = g.add(8, 0, 1)?;
        let ids = [
            0,
            g.add(8, 0, 0)?,
            xy,
            g.add(8, 0, 6)?,
            g.add(9, 0, 1)?,
            g.add(8, 0, 8)?,
        ];
        if ids[1] != 3 || xy != g.add(8, 1, 0)? || ids.iter().any(|&i| g.0[i].dim != Some([0; 3])) {
            return Err("basis");
        }
        let mut it = std::str::from_utf8(raw)
            .map_err(|_| "text")?
            .split_whitespace();
        let n = it
            .next()
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|n| (1..=16).contains(n))
            .ok_or("count")?;
        let mut values = [[0.; 7]; MAX];
        for _ in 0..n {
            let mut scalar = || {
                it.next()
                    .and_then(|s| s.parse::<f64>().ok())
                    .filter(|v| v.is_finite())
                    .ok_or("value")
            };
            let (x, y) = (scalar()?, scalar()?);
            if x.abs() > 1. || !(0. ..=4.).contains(&y) {
                return Err("domain");
            }
            let a = [[x, y, 0.]; 7];
            for i in 0..g.0.len() {
                values[i] = g.eval(i, &a, &values);
            }
            for &i in &ids {
                let v = values[i][0];
                if !v.is_finite() || v.abs() > 32. {
                    write!(out, " {i}:?").map_err(|_| "out")?;
                } else {
                    write!(out, " {i}:{v}").map_err(|_| "out")?;
                }
            }
            writeln!(out).map_err(|_| "out")?;
            lease.charge(0)?;
        }
        if it.next().is_some() {
            return Err("extra");
        }
        Ok(())
    })
}

// Exact integer evaluation of polynomial nodes on a unisolvent tensor grid.
// Sizes and degree checked before assigning a polynomial certificate.
pub(super) fn identities(raw: &[u8]) -> Result<()> {
    if !raw.is_empty() {
        return Err("packet");
    }
    root(600000, |lease, _, out| {
        let g = Graph::new([1, 0, 0], [0, 1, 0])?;
        let mut degree = [None; MAX];
        let mut table = [[0i64; 25]; MAX];
        for (i, &Node { op, l, r, dim, .. }) in g.0.iter().enumerate() {
            if dim.is_none() {
                continue;
            }
            degree[i] = match op {
                0 | 1 => Some(1usize),
                2 | 10 | 11 => Some(0),
                3 => degree[l].map(|a| 2 * a),
                6..=8 => degree[l]
                    .zip(degree[r])
                    .map(|(a, b)| if op == 8 { a + b } else { a.max(b) }),
                _ => None,
            };
            if degree[i].is_none_or(|d| d > 4) {
                continue;
            }
            for k in 0..25 {
                let a = table[l][k];
                let b = table[r][k];
                table[i][k] = match op {
                    0 => Some(k as i64 / 5 - 2),
                    1 => Some(k as i64 % 5 - 2),
                    2 => Some(1),
                    10 => Some(2),
                    11 => Some(0),
                    3 => a.checked_mul(a),
                    6 => a.checked_add(b),
                    7 => a.checked_sub(b),
                    8 => a.checked_mul(b),
                    _ => None,
                }
                .ok_or("polynomial")?;
            }
            for j in 0..i {
                if degree[j].is_some_and(|d| d <= 4) && g.0[j].dim == dim && table[i] == table[j] {
                    writeln!(out, "{j} {i}").map_err(|_| "pair")?;
                }
            }
            lease.charge(0)?;
        }
        Ok(())
    })
}
#[test]
fn dimension_and_scope19() {
    assert!(relationship(b"1 1 4.01").is_err());
    assert!(relationship(b"1 1 0 9").is_err());
    assert!(identities(b"answer").is_err());
}
