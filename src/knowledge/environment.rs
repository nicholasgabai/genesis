use crate::{Result, kernel::Units, positive};
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Model {
    Classical,
    StrongField,
}
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Physical {
    pub units: Units,
    pub gravity: Option<f64>,
    pub model: Option<Model>,
    pub low_speed: Option<bool>,
    pub sphere: Option<bool>,
    pub inertial: Option<bool>,
    pub phase_wave: Option<bool>,
}
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Numerics {
    pub tolerance: f64,
}
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct Environment {
    pub physical: Physical,
    pub numerical: Numerics,
}
impl Environment {
    pub fn classical(units: Units) -> Self {
        Self {
            physical: Physical {
                units,
                gravity: Some(units.g()),
                model: Some(Model::Classical),
                low_speed: Some(true),
                sphere: Some(true),
                inertial: Some(true),
                phase_wave: Some(true),
            },
            numerical: Numerics { tolerance: 1e-12 },
        }
    }
    pub(super) fn validate(self) -> Result<()> {
        positive(self.numerical.tolerance)?;
        if self.numerical.tolerance > 1. {
            return Err("invalid tolerance");
        }
        if let Some(g) = self.physical.gravity {
            positive(g)?;
        }
        Ok(())
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Decision {
    Applicable,
    Inapplicable,
    Insufficient,
    Unsupported,
    Invalid,
}
