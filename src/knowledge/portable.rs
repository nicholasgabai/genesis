//! The portable key is the complete schema-1 byte string.
use super::*;
use crate::{Result, kernel::Units};
use std::fmt::Write;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Portable([u8; 49]);
fn flag(v: Option<bool>) -> u8 {
    match v {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    }
}
fn number(data: &[u8]) -> f64 {
    f64::from_bits(u64::from_be_bytes(
        data.try_into().expect("fixed eight-byte field"),
    ))
}
impl Environment {
    pub fn encode(self) -> Result<Portable> {
        self.validate()?;
        let p = self.physical;
        let mut x = [0u8; 49];
        x[0] = 1;
        x[1] = match p.units {
            Units::Si => 1,
            Units::Normalized => 2,
        };
        for (chunk, f) in
            x[2..26]
                .as_chunks_mut::<8>()
                .0
                .iter_mut()
                .zip([1., 1., p.units.seconds()])
        {
            chunk.copy_from_slice(&f.to_be_bytes())
        }
        if let Some(g) = p.gravity {
            x[26] = 1;
            x[27..35].copy_from_slice(&g.to_be_bytes())
        }
        x[35] = match p.model {
            None => 0,
            Some(Model::Classical) => 1,
            Some(Model::StrongField) => 2,
        };
        x[36..40].copy_from_slice(&[
            flag(p.low_speed),
            flag(p.sphere),
            flag(p.inertial),
            flag(p.phase_wave),
        ]);
        x[40] = 64;
        x[41..].copy_from_slice(&self.numerical.tolerance.to_be_bytes());
        Ok(Portable(x))
    }
}
impl Portable {
    pub(crate) fn from_bytes(bytes: [u8; 49]) -> Result<Self> {
        let p = Self(bytes);
        p.decode()?;
        Ok(p)
    }
    pub fn bytes(&self) -> &[u8; 49] {
        &self.0
    }
    pub fn hex(&self) -> String {
        let mut s = String::with_capacity(98);
        for b in self.0 {
            write!(s, "{b:02x}").expect("string write")
        }
        s
    }
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() != 98 || !text.is_ascii() {
            return Err("identity: malformed length");
        }
        let mut bytes = [0; 49];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b =
                u8::from_str_radix(&text[2 * i..2 * i + 2], 16).map_err(|_| "identity: bad hex")?;
        }
        let key = Self(bytes);
        key.decode()?;
        if key.hex() != text {
            return Err("identity: noncanonical hex");
        }
        Ok(key)
    }
    pub fn decode(self) -> Result<Environment> {
        let x = self.0;
        if x[0] != 1 {
            return Err("identity: unsupported schema");
        }
        let units = match x[1] {
            1 => Units::Si,
            2 => Units::Normalized,
            _ => return Err("identity: units"),
        };
        let decode = |v| match v {
            0 => Ok(None),
            1 => Ok(Some(false)),
            2 => Ok(Some(true)),
            _ => Err("identity: flag"),
        };
        let physical = Physical {
            units,
            gravity: match x[26] {
                0 => None,
                1 => Some(number(&x[27..35])),
                _ => return Err("identity: G tag"),
            },
            model: match x[35] {
                0 => None,
                1 => Some(Model::Classical),
                2 => Some(Model::StrongField),
                _ => return Err("identity: model"),
            },
            low_speed: decode(x[36])?,
            sphere: decode(x[37])?,
            inertial: decode(x[38])?,
            phase_wave: decode(x[39])?,
        };
        let env = Environment {
            physical,
            numerical: Numerics {
                tolerance: number(&x[41..]),
            },
        };
        if env.encode()? != self {
            return Err("identity: noncanonical content");
        }
        Ok(env)
    }
}
impl Registry {
    pub fn export(&self, id: EnvId) -> Result<Portable> {
        self.environment(id)?.encode()
    }
    pub fn import(&mut self, expected: Portable, content: &[u8]) -> Result<EnvId> {
        if expected.bytes() != content {
            return Err("identity: modified content");
        }
        self.intern(expected.decode()?)
    }
}
/// The source occurrence survives independently of either registry lifetime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transfer {
    pub source_occurrence: u128,
    pub identity: Portable,
    pub content: [u8; 49],
}
impl Registry {
    pub fn send_environment(&self, id: EnvId, source_occurrence: u128) -> Result<Transfer> {
        let identity = self.export(id)?;
        Ok(Transfer {
            source_occurrence,
            identity,
            content: *identity.bytes(),
        })
    }
    pub fn receive_environment(&mut self, t: &Transfer) -> Result<EnvId> {
        self.import(t.identity, &t.content)
    }
}
