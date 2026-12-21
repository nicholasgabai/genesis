use crate::{Result, positive};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Units {
    Si,
    Normalized,
}
pub const SI_G: f64 = 6.67430e-11;
impl Units {
    pub fn g(self) -> f64 {
        match self {
            Self::Si => SI_G,
            Self::Normalized => 1.,
        }
    }
    pub fn seconds(self) -> f64 {
        match self {
            Self::Si => 1.,
            Self::Normalized => 1. / SI_G.sqrt(),
        }
    }
    pub fn convert_time(self, value: f64, to: Self) -> Result<f64> {
        crate::finite(value * self.seconds() / to.seconds())
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Law {
    pub units: Units,
    pub eps: f64,
    pub dt: f64,
}
impl Law {
    pub fn validate(self) -> Result<()> {
        positive(self.eps)?;
        positive(self.eps * self.eps)?;
        positive(self.dt * 0.5)?;
        Ok(())
    }
}
