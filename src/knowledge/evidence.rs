use super::*;
use crate::{Result, buffer, finite};
pub const EVIDENCE_LIMIT: usize = 256;
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reference {
    Analytic(Value),
    G0(Value),
    Metamorphic(Value),
    Policy(Decision),
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    NumericalPass,
    NumericalFail,
    PolicyPass,
    PolicyFail,
    Rejected,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Signature {
    pub experiment: u64,
    pub key: Key,
    environment: EnvId,
    pub input: State,
    pub observed: Option<Value>,
    pub decision: Decision,
    pub reference: Reference,
    pub errors: Option<(f64, f64)>,
    pub verdict: Verdict,
    pub work: usize,
    pub provenance: &'static str,
}
impl Signature {
    pub fn environment(&self) -> EnvId {
        self.environment
    }
}
pub struct Journal {
    anchor: Option<EnvId>,
    entries: Vec<Signature>,
}
impl Journal {
    pub fn new() -> Result<Self> {
        Ok(Self {
            anchor: None,
            entries: buffer(EVIDENCE_LIMIT)?,
        })
    }
    pub fn entries(&self) -> &[Signature] {
        &self.entries
    }
    pub fn bytes(&self) -> usize {
        size_of::<Self>() + self.entries.capacity() * size_of::<Signature>()
    }
    pub fn record(&mut self, registry: &Registry, signature: Signature) -> Result<()> {
        registry.environment(signature.environment)?;
        if let Some(anchor) = self.anchor {
            registry.environment(anchor)?;
        }
        if self.entries.len() >= EVIDENCE_LIMIT {
            return Err("budget: evidence");
        }
        self.anchor = Some(signature.environment);
        self.entries.push(signature);
        Ok(())
    }
}
impl Registry {
    pub fn verify(
        &self,
        experiment: u64,
        key: Key,
        id: EnvId,
        input: &State,
        reference: Reference,
        b: &mut Budget,
    ) -> Result<Signature> {
        let e = self.environment(id)?;
        let start = b.remaining();
        b.charge(1)?;
        let r = equation(key)?;

        let (observed, decision) = match r.evaluate(input, e) {
            Ok(v) => (Some(v), Decision::Applicable),
            Err(d) => (None, d),
        };
        let mut errors = None;
        let verdict = match (reference, observed) {
            (Reference::Policy(expected), _) => {
                if decision == expected {
                    Verdict::PolicyPass
                } else {
                    Verdict::PolicyFail
                }
            }
            (_, None) => Verdict::Rejected,
            (Reference::Analytic(v) | Reference::G0(v) | Reference::Metamorphic(v), Some(x)) => {
                b.charge(1)?;
                if !r.output.valid(v) {
                    return Err("invalid reference");
                }
                let abs = x.distance(v)?;
                let normalized = abs / finite(v.magnitude())?.max(1.);
                errors = Some((abs, normalized));
                if normalized <= e.numerical.tolerance {
                    Verdict::NumericalPass
                } else {
                    Verdict::NumericalFail
                }
            }
        };
        Ok(Signature {
            experiment,
            key,
            environment: id,
            input: *input,
            observed,
            decision,
            reference,
            errors,
            verdict,
            work: start - b.remaining(),
            provenance: r.source,
        })
    }
}
