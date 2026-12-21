use crate::{Result, kernel::Units, math::V};
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Mass = 0,
    Radius = 1,
    Volume = 2,
    Density = 3,
    Position = 4,
    Velocity = 5,
    Speed = 6,
    Acceleration = 7,
    Momentum = 8,
    Force = 9,
    Energy = 10,
    Frequency = 11,
    Wavelength = 12,
    WaveSpeed = 13,
    SurfaceGravity = 14,
    Confidence = 15,
}
use Field::*;
pub const FIELDS: [Field; 16] = [
    Mass,
    Radius,
    Volume,
    Density,
    Position,
    Velocity,
    Speed,
    Acceleration,
    Momentum,
    Force,
    Energy,
    Frequency,
    Wavelength,
    WaveSpeed,
    SurfaceGravity,
    Confidence,
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dimension {
    Physical([i8; 3]),
    Information,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    Scalar(f64),
    Vector(V),
}
impl Value {
    pub(super) fn lost_component(self, output: Self) -> bool {
        match (self, output) {
            (Self::Scalar(x), Self::Scalar(y)) => x != 0. && y == 0.,
            (Self::Vector(v), Self::Scalar(y)) => v != V::default() && y == 0.,
            (Self::Vector(V(x, y, z)), Self::Vector(V(a, b, c))) => {
                (x != 0. && a == 0.) || (y != 0. && b == 0.) || (z != 0. && c == 0.)
            }
            _ => false,
        }
    }
    pub fn magnitude(self) -> f64 {
        match self {
            Self::Scalar(x) => x.abs(),
            Self::Vector(V(x, y, z)) => x.hypot(y).hypot(z),
        }
    }
    pub fn distance(self, other: Self) -> Result<f64> {
        crate::finite(match (self, other) {
            (Self::Scalar(a), Self::Scalar(b)) => (a - b).abs(),
            (Self::Vector(a), Self::Vector(b)) => Self::Vector(a - b).magnitude(),
            _ => return Err("shape mismatch"),
        })
    }
}
impl Field {
    pub fn bit(self) -> u16 {
        1 << self as u8
    }
    pub fn dimension(self) -> Dimension {
        Dimension::Physical(match self {
            Mass => [1, 0, 0],
            Radius | Position | Wavelength => [0, 1, 0],
            Volume => [0, 3, 0],
            Density => [1, -3, 0],
            Velocity | Speed | WaveSpeed => [0, 1, -1],
            Acceleration | SurfaceGravity => [0, 1, -2],
            Momentum => [1, 1, -1],
            Force => [1, 1, -2],
            Energy => [1, 2, -2],
            Frequency => [0, 0, -1],
            Confidence => return Dimension::Information,
        })
    }
    pub fn vector(self) -> bool {
        matches!(self, Position | Velocity | Acceleration | Momentum | Force)
    }
    pub fn valid(self, v: Value) -> bool {
        match v {
            Value::Vector(p) => self.vector() && p.check().is_ok(),
            Value::Scalar(x) => {
                !self.vector()
                    && x.is_finite()
                    && match self {
                        Confidence => (0.0..=1.).contains(&x),
                        Speed | Energy => x >= 0.,
                        _ => x > 0.,
                    }
            }
        }
    }
    pub fn convert(self, v: Value, from: Units, to: Units) -> Result<Value> {
        let Dimension::Physical([_, _, t]) = self.dimension() else {
            return Err("informational field");
        };
        if !self.valid(v) {
            return Err("invalid value");
        }
        let factor = (from.seconds() / to.seconds()).powi(t.into());
        let out = match v {
            Value::Vector(x) => Value::Vector(x * factor),
            Value::Scalar(x) => Value::Scalar(x * factor),
        };
        if !self.valid(out) || v.lost_component(out) {
            return Err("conversion range");
        }
        Ok(out)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    object: u64,
    units: Units,
    mask: u16,
    values: [Option<Value>; 16],
}
impl State {
    pub fn new(object: u64, units: Units) -> Self {
        Self {
            object,
            units,
            mask: 0,
            values: [None; 16],
        }
    }
    pub fn object(&self) -> u64 {
        self.object
    }
    pub fn units(&self) -> Units {
        self.units
    }
    pub fn mask(&self) -> u16 {
        self.mask
    }
    pub fn get(&self, f: Field) -> Option<Value> {
        self.values[f as usize]
    }
    pub fn bind(
        &mut self,
        object: u64,
        units: Units,
        f: Field,
        dimension: Dimension,
        v: Value,
    ) -> Result<()> {
        if object != self.object || self.units != units || dimension != f.dimension() || !f.valid(v)
        {
            return Err("invalid binding");
        }
        if self.get(f).is_some() {
            return Err("duplicate field");
        }
        self.values[f as usize] = Some(v);
        self.mask |= f.bit();
        Ok(())
    }
    pub fn put(&mut self, f: Field, v: Value) -> Result<()> {
        self.bind(self.object, self.units, f, f.dimension(), v)
    }
}
