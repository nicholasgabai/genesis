use crate::{Result, buffer};
pub const MAX_MIX: usize = 64;
pub struct Table(Vec<Vec<(u8, f64)>>);
impl Table {
    pub fn new() -> Result<Self> {
        Ok(Self(buffer(MAX_MIX)?))
    }
    pub fn intern(&mut self, data: &[(u8, f64)]) -> Result<u16> {
        if data.is_empty() || data.len() > 118 {
            return Err("composition size");
        }
        let mut v = buffer(data.len())?;
        v.extend_from_slice(data);
        v.sort_unstable_by_key(|x| x.0);
        let mut last = 0;
        let mut sum = 0.;
        for &(z, f) in &v {
            if z <= last || z > 118 || !f.is_finite() || f < 0. {
                return Err("invalid element or fraction");
            }
            last = z;
            sum += f;
        }
        if (sum - 1.).abs() > 1e-12 {
            return Err("mass fraction sum");
        }
        if let Some(i) = self.0.iter().position(|w| w == &v) {
            return Ok(i as u16);
        }
        if self.0.len() >= MAX_MIX {
            return Err("composition limit");
        }
        self.0.push(v);
        Ok((self.0.len() - 1) as u16)
    }
    pub fn get(&self, k: u16) -> Result<&[(u8, f64)]> {
        self.0
            .get(k as usize)
            .map(Vec::as_slice)
            .ok_or("invalid composition")
    }
    pub fn bytes(&self) -> usize {
        self.0.capacity() * size_of::<Vec<(u8, f64)>>()
            + self
                .0
                .iter()
                .map(|v| v.capacity() * size_of::<(u8, f64)>())
                .sum::<usize>()
    }
}
