use super::*;
use crate::{Result, buffer, finite};
use std::f64::consts::TAU;
#[derive(Default, Copy, Clone, Debug, PartialEq)]
pub struct C(pub f64, pub f64);
impl C {
    pub fn conj(self) -> Self {
        C(self.0, -self.1)
    }
    pub fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    pub fn square(self) -> Result<f64> {
        finite(self.0 * self.0 + self.1 * self.1)
    }
    pub fn phase(self) -> Result<Option<f64>> {
        self.check()?;
        Ok((self != C::default()).then(|| self.1.atan2(self.0)))
    }
    pub fn scale(self, k: f64) -> Self {
        C(self.0 * k, self.1 * k)
    }
    pub fn check(self) -> Result<Self> {
        finite(self.0)?;
        finite(self.1)?;
        Ok(self)
    }
    pub fn cis(a: f64) -> Self {
        let (s, c) = a.sin_cos();
        C(c, s)
    }
}
impl std::ops::Add for C {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        C(self.0 + r.0, self.1 + r.1)
    }
}
impl std::ops::Sub for C {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        C(self.0 - r.0, self.1 - r.1)
    }
}
impl std::ops::Mul for C {
    type Output = Self;
    fn mul(self, r: Self) -> Self {
        C(self.0 * r.0 - self.1 * r.1, self.1 * r.0 + self.0 * r.1)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    Dft,
    Fft,
}
pub struct Transform {
    front: Vec<C>,
    back: Vec<C>,
    limit: usize,
}
impl Transform {
    pub fn new(limit: usize) -> Result<Self> {
        if limit == 0 || limit > N_MAX {
            return Err("transform capacity");
        }
        let t = Self {
            front: buffer(limit)?,
            back: buffer(limit)?,
            limit,
        };
        allocation(0, t.bytes(), 0)?;
        Ok(t)
    }
    pub fn bytes(&self) -> usize {
        (self.front.capacity() + self.back.capacity()) * size_of::<C>()
    }
    pub fn last(&self) -> &[C] {
        &self.front
    }
    pub fn apply(
        &mut self,
        input: &[C],
        method: Method,
        inverse: bool,
        m: &mut Meter,
    ) -> Result<&[C]> {
        let n = input.len();
        if n == 0 || n > self.limit {
            return Err("invalid length");
        }
        let sign = if inverse { 1. } else { -1. };
        let scale = if inverse { 1. / n as f64 } else { 1. };
        self.back.clear();
        match method {
            Method::Dft => {
                if n > DFT_MAX {
                    return Err("DFT length");
                }
                m.charge(n.checked_mul(n).ok_or("budget: DFT")?, 0, 0, n)?;
                for k in 0..n {
                    m.check()?;
                    let mut sum = C::default();
                    for (j, &x) in input.iter().enumerate() {
                        let phase = sign * TAU * ((k * j) % n) as f64 / n as f64;
                        sum = sum + x * C::cis(phase);
                    }
                    self.back.push(sum.scale(scale).check()?);
                }
            }
            Method::Fft => {
                if !n.is_power_of_two() {
                    return Err("FFT length");
                }
                let bits = n.ilog2();
                m.charge(
                    0,
                    (n / 2).checked_mul(bits as usize).ok_or("budget: FFT")?,
                    0,
                    2 * n,
                )?;
                for i in 0..n {
                    if i % 1024 == 0 {
                        m.check()?
                    }
                    let j = if bits == 0 {
                        0
                    } else {
                        i.reverse_bits() >> (usize::BITS - bits)
                    };
                    self.back.push(input[j].check()?);
                }
                for stage in 1..=bits {
                    let width = 1usize << stage;
                    let half = width / 2;
                    let mut count = 0;
                    for j in 0..half {
                        let w = C::cis(sign * TAU * j as f64 / width as f64);
                        for block in self.back.chunks_exact_mut(width) {
                            if count % 1024 == 0 {
                                m.check()?
                            }
                            count += 1;
                            let a = block[j];
                            let b = block[j + half] * w;
                            block[j] = (a + b).check()?;
                            block[j + half] = (a - b).check()?;
                        }
                    }
                }
                if inverse {
                    for v in &mut self.back {
                        *v = v.scale(scale)
                    }
                }
            }
        }
        m.check()?;
        std::mem::swap(&mut self.back, &mut self.front);
        Ok(self.last())
    }
}
pub fn relative(a: &[C], b: &[C], floor: f64) -> Result<f64> {
    if a.len() != b.len() || a.is_empty() {
        return Err("shape");
    }
    let mut norm = 0f64;
    let mut err = 0f64;
    for (&x, &y) in a.iter().zip(b) {
        norm = norm.hypot(x.abs());
        err = err.hypot((x - y).abs())
    }
    finite(finite(err)? / finite(norm)?.max(crate::positive(floor)?))
}
