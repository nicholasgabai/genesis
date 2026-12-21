use super::{
    Decision::{self, *},
    Field::*,
    Value::*,
    *,
};
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Key(pub u16, pub u16);
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Domain {
    Spherical,
    Material,
    Motion,
    NewtonianSurface,
    Wave,
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Op {
    Ball,
    Ratio,
    Product,
    Quotient,
    Norm,
    FromVelocity,
    FromMomentum,
    Surface,
    Phase,
}
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Equation {
    pub key: Key,
    pub name: &'static str,
    pub op: Op,
    pub inputs: &'static [Field],
    pub output: Field,
    pub domain: Domain,
    pub source: &'static str,
    pub classification: &'static str,
}
macro_rules! rule {
    ($id:literal, $name:literal, $op:ident, [$($f:ident),+], $out:ident, $domain:ident) => {
        Equation {
            key: Key($id, 1),
            name: $name,
            op: Op::$op,
            inputs: &[$($f),+],
            output: $out,
            domain: Domain::$domain,
            source: concat!("docs/G2_REGISTRY.md#eq", $id),
            classification: "supplied; numerical fixtures",
        }
    };
}
pub static RULES: [Equation; 11] = [
    rule!(1, "spherical volume", Ball, [Radius], Volume, Spherical),
    rule!(2, "mean density", Ratio, [Mass, Volume], Density, Material),
    rule!(
        3,
        "linear momentum",
        Product,
        [Velocity, Mass],
        Momentum,
        Motion
    ),
    rule!(4, "velocity", Quotient, [Momentum, Mass], Velocity, Motion),
    rule!(5, "speed", Norm, [Velocity], Speed, Motion),
    rule!(
        6,
        "kinetic energy from velocity",
        FromVelocity,
        [Velocity, Mass],
        Energy,
        Motion
    ),
    rule!(
        7,
        "kinetic energy from momentum",
        FromMomentum,
        [Momentum, Mass],
        Energy,
        Motion
    ),
    rule!(8, "net force", Product, [Acceleration, Mass], Force, Motion),
    rule!(
        9,
        "acceleration",
        Quotient,
        [Force, Mass],
        Acceleration,
        Motion
    ),
    rule!(
        10,
        "surface gravity",
        Surface,
        [Mass, Radius],
        SurfaceGravity,
        NewtonianSurface
    ),
    rule!(
        11,
        "wavelength",
        Phase,
        [WaveSpeed, Frequency],
        Wavelength,
        Wave
    ),
];
pub fn equation(key: Key) -> crate::Result<&'static Equation> {
    RULES
        .get(usize::from(key.0).wrapping_sub(1))
        .filter(|r| r.key == key)
        .ok_or("unknown equation version")
}
pub fn check_catalog(keys: &[Key]) -> crate::Result<()> {
    if keys.len() > RULES.len() {
        return Err("equation limit");
    }
    let mut seen = 0u16;
    for &k in keys {
        let r = equation(k)?;
        let bit = 1 << r.key.0;
        if seen & bit != 0 {
            return Err("duplicate equation version");
        }
        seen |= bit;
    }
    Ok(())
}
impl Equation {
    /// Independently infer the output M,L,T exponents from the operation.
    pub fn dimensions_match(&self) -> bool {
        let Some(first) = self.inputs.first() else {
            return false;
        };
        let Dimension::Physical(a) = first.dimension() else {
            return false;
        };
        let b = match self.inputs.get(1).map(|f| f.dimension()) {
            Some(Dimension::Physical(b)) => b,
            None => [0; 3],
            _ => return false,
        };
        let g = [-1, 3, -2];
        let result = std::array::from_fn(|i| match self.op {
            Op::Ball => 3 * a[i],
            Op::Ratio | Op::Quotient | Op::Phase => a[i] - b[i],
            Op::Product => a[i] + b[i],
            Op::Norm => a[i],
            Op::FromVelocity => 2 * a[i] + b[i],
            Op::FromMomentum => 2 * a[i] - b[i],
            Op::Surface => g[i] + a[i] - 2 * b[i],
        });
        self.output.dimension() == Dimension::Physical(result)
    }
    pub fn mask(&self) -> u16 {
        self.inputs.iter().fold(0, |m, f| m | f.bit())
    }
    pub(super) fn conditions(&self, e: &Environment) -> Decision {
        use Domain::*;
        let p = e.physical;
        if p.model == Some(Model::StrongField) {
            return Unsupported;
        }
        if p.model.is_none() {
            return Insufficient;
        }
        match self.domain {
            Spherical | NewtonianSurface => match p.sphere {
                None => Insufficient,
                Some(false) => Inapplicable,
                Some(true) if self.domain == NewtonianSurface && p.gravity.is_none() => {
                    Insufficient
                }
                _ => Applicable,
            },
            Motion => match (p.inertial, p.low_speed) {
                (_, Some(false)) => Unsupported,
                (Some(false), _) => Inapplicable,
                (Some(true), Some(true)) => Applicable,
                _ => Insufficient,
            },
            Material => Applicable,
            Wave => match p.phase_wave {
                Some(true) => Applicable,
                Some(false) => Inapplicable,
                None => Insufficient,
            },
        }
    }
    pub fn applicability(&self, s: &State, e: &Environment) -> Decision {
        if e.validate().is_err() || s.units() != e.physical.units {
            return Invalid;
        }
        if !self.inputs.iter().all(|&f| s.get(f).is_some()) {
            return Insufficient;
        }
        self.conditions(e)
    }
    pub fn evaluate(&self, s: &State, e: &Environment) -> std::result::Result<Value, Decision> {
        let d = self.applicability(s, e);
        if d != Applicable {
            return Err(d);
        }
        let a = s.get(*self.inputs.first().ok_or(Invalid)?);
        let b = self.inputs.get(1).and_then(|&f| s.get(f));
        let v = match (self.op, a, b) {
            (Op::Ball, Some(Scalar(r)), None) => Scalar(4. * std::f64::consts::PI / 3. * r.powi(3)),
            (Op::Ratio | Op::Phase, Some(Scalar(x)), Some(Scalar(y))) => Scalar(x / y),
            (Op::Product, Some(Vector(v)), Some(Scalar(m))) => Vector(v * m),
            (Op::Quotient, Some(Vector(v)), Some(Scalar(m))) => {
                Vector(crate::math::V(v.0 / m, v.1 / m, v.2 / m))
            }
            (Op::Norm, Some(v @ Vector(_)), None) => Scalar(v.magnitude()),
            (Op::FromVelocity, Some(Vector(v)), Some(Scalar(m))) => Scalar(0.5 * m * v.dot(v)),
            (Op::FromMomentum, Some(Vector(p)), Some(Scalar(m))) => Scalar(0.5 * p.dot(p) / m),
            (Op::Surface, Some(Scalar(m)), Some(Scalar(r))) => {
                Scalar(e.physical.gravity.ok_or(Insufficient)? * m / r / r)
            }
            _ => return Err(Invalid),
        };
        if !self.output.valid(v) || a.is_some_and(|input| input.lost_component(v)) {
            return Err(Invalid);
        }
        Ok(v)
    }
}
