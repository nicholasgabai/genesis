use super::*;
use crate::{Result, buffer, finite, positive};
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Metric {
    Euclidean,
    Cosine,
    Full,
    Reduced,
    Rerank,
    Shift,
}
#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub key: Dataset,
    pub distance: f64,
}
pub const KEPT: usize = 9;
fn distance(a: &Signal, b: &Signal, metric: Metric) -> Result<f64> {
    let n = a.samples().len();
    let sum = match metric {
        Metric::Euclidean => a
            .samples()
            .iter()
            .zip(b.samples())
            .map(|(u, v)| (u - v) * (u - v))
            .sum::<f64>(),
        Metric::Full | Metric::Reduced | Metric::Rerank => {
            let len = if metric == Metric::Full { n } else { KEPT };
            if len != n && n < 2 * KEPT {
                return Err("insufficient bins");
            }
            let mut err = 0.;
            for i in 0..len {
                let d = (a.spectrum()[i] - b.spectrum()[i]).square()?;
                err += if i > 0 && len < n { 2. * d } else { d };
            }
            err / n as f64
        }
        _ => return Err("distance metric"),
    };
    finite(sum.sqrt())
}
fn norm(s: &Signal) -> Result<f64> {
    positive(s.samples().iter().map(|x| x * x).sum::<f64>()).map(f64::sqrt)
}
fn rank(hits: &mut [Hit]) {
    hits.sort_unstable_by(|a, b| {
        a.distance
            .total_cmp(&b.distance)
            .then(a.key.0.cmp(&b.key.0))
            .then(a.key.1.cmp(&b.key.1))
    });
    // Anchor tolerance groups to the smallest distance, avoiding a non-transitive comparator.
    let mut first = 0;
    while first < hits.len() {
        let mut end = first + 1;
        while end < hits.len() && hits[end].distance - hits[first].distance <= 1e-10 {
            end += 1
        }
        hits[first..end].sort_unstable_by_key(|h| (h.key.0, h.key.1));
        first = end;
    }
}
impl Lab {
    pub fn search(
        &mut self,
        query: Handle,
        gallery: &[Handle],
        metric: Metric,
    ) -> Result<Vec<Hit>> {
        self.registry.environment(query.env)?;
        if gallery.is_empty() || gallery.len() > ACTIVE {
            return Err("gallery size");
        }
        let a = find(&self.signals, query)?;
        let n = a.samples().len();
        let mut hits = buffer(gallery.len())?;
        for (index, &h) in gallery.iter().enumerate() {
            self.registry.environment(h.env)?;
            if h.env != query.env || h == query || gallery[..index].contains(&h) {
                return Err("incompatible gallery");
            }
            let b = find(&self.signals, h)?;
            if b.samples().len() != n {
                return Err("shape");
            }
            a.metadata().compatible(b.metadata())?;
            self.meter.charge(
                0,
                0,
                1,
                match metric {
                    Metric::Reduced | Metric::Rerank => KEPT,
                    _ => 4 * n,
                },
            )?;
            let d = match metric {
                Metric::Cosine => {
                    1. - a
                        .samples()
                        .iter()
                        .zip(b.samples())
                        .map(|(x, y)| x * y)
                        .sum::<f64>()
                        / positive(norm(a)? * norm(b)?)?
                }
                Metric::Shift => {
                    self.input.clear();
                    self.input.extend(
                        a.spectrum()
                            .iter()
                            .zip(b.spectrum())
                            .map(|(&u, &v)| u.conj() * v),
                    );
                    let z = self
                        .fft
                        .apply(&self.input, Method::Fft, true, &mut self.meter)?;
                    1. - z.iter().map(|v| v.0).fold(f64::NEG_INFINITY, f64::max)
                        / positive(norm(a)? * norm(b)?)?
                }
                _ => distance(a, b, metric)?,
            };
            hits.push(Hit {
                key: b.key(),
                distance: finite(d)?,
            })
        }
        rank(&mut hits);
        if metric == Metric::Rerank {
            hits.truncate(6);
            for h in &mut hits {
                self.meter.charge(0, 0, 1, n)?;
                let b = self.get(
                    *gallery
                        .iter()
                        .find(|g| g.key == h.key)
                        .ok_or("missing gallery")?,
                )?;
                h.distance = distance(a, b, Metric::Euclidean)?;
            }
            rank(&mut hits)
        }
        self.meter.check()?;
        Ok(hits)
    }
    pub fn reduced_error(&mut self, h: Handle) -> Result<f64> {
        let a = self.get(h)?;
        let n = a.samples().len();
        if n < 2 * KEPT {
            return Err("insufficient bins");
        }
        self.meter.charge(0, 0, 0, n)?;
        let a = find(&self.signals, h)?;
        self.input.clear();
        self.input.extend_from_slice(a.spectrum());
        self.input[KEPT..=n - KEPT].fill(C::default());
        let z = self
            .fft
            .apply(&self.input, Method::Fft, true, &mut self.meter)?;
        let mut err = 0f64;
        for (&x, &y) in a.samples().iter().zip(z) {
            err = err.hypot((C(x, 0.) - y).abs())
        }
        finite(err / norm(a)?)
    }
}
