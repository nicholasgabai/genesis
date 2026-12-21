use super::*;
use crate::{Result, buffer};
pub const DEPTH_LIMIT: usize = 8;
pub const DERIVATION_LIMIT: usize = 11;
#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Relation {
    New,
    Confirmed,
    Conflict,
}
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Derivation {
    pub equation: Key,
    pub environment: EnvId,
    pub object: u64,
    pub depth: usize,
    pub value: Value,
    pub relation: Relation,
}
#[derive(Debug, PartialEq)]
pub struct Chain {
    pub state: State,
    pub paths: Vec<Derivation>,
    pub truncated: bool,
}
impl Registry {
    pub fn compose(
        &mut self,
        input: &State,
        id: EnvId,
        depth: usize,
        b: &mut Budget,
    ) -> Result<Chain> {
        let e = *self.environment(id)?;
        if depth > DEPTH_LIMIT {
            return Err("budget: depth");
        }
        b.charge(1)?;
        let mut state = *input;

        let mut paths = buffer(DERIVATION_LIMIT)?;
        let mut used = 0u16;
        for layer in 1..=depth {
            let snapshot = state;
            let rules = self.resolve(&snapshot, id, Mode::Cached, b)?;
            for r in Matches(rules.0 & !used).iter() {
                b.charge(1)?;
                if paths.len() == DERIVATION_LIMIT {
                    return Err("budget: derivations");
                }
                let value = r
                    .evaluate(&snapshot, &e)
                    .map_err(|_| "invalid numerical result")?;
                let relation = if let Some(previous) = state.get(r.output) {
                    if value.distance(previous)?
                        <= e.numerical.tolerance * crate::finite(previous.magnitude())?.max(1.)
                    {
                        Relation::Confirmed
                    } else {
                        Relation::Conflict
                    }
                } else {
                    state.put(r.output, value)?;
                    Relation::New
                };
                paths.push(Derivation {
                    equation: r.key,
                    environment: id,
                    object: state.object(),
                    depth: layer,
                    value,
                    relation,
                });
                used |= 1 << (r.key.0 - 1);
            }
            if state.mask() == snapshot.mask() {
                break;
            }
        }
        let truncated = self.resolve(&state, id, Mode::Cached, b)?.0 & !used != 0;
        b.charge(0)?;
        Ok(Chain {
            state,
            paths,
            truncated,
        })
    }
}
