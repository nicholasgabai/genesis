//! Monotone, single-object AND/OR planning over the immutable G2 catalog.
use super::*;
use crate::{Result, buffer, math::V};
use Field::*;
use Value::*;
const STATES: usize = 256;
const EMPTY: Key = Key(0, 0);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Search {
    Scan,
    Indexed,
    Backward,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchVerdict {
    Found,
    Missing(u16),
    Underdetermined,
    Context(Decision),
    Impossible,
    Cutoff,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    context: Portable,
    object: u64,
    variables: u16,
    target: Field,
    keys: [Key; DEPTH_LIMIT],
    len: usize,
}
impl Plan {
    pub fn steps(&self) -> &[Key] {
        &self.keys[..self.len]
    }
    /// Bind fresh typed constants. Only a topology is reused, never a result.
    pub fn run(
        &self,
        reg: &Registry,
        id: EnvId,
        bindings: &State,
        b: &mut Budget,
    ) -> Result<Value> {
        b.charge(1)?;
        let env = reg.environment(id)?;
        if reg.export(id)? != self.context
            || bindings.object() != self.object
            || bindings.mask() != self.variables
            || bindings.units() != env.physical.units
        {
            return Err("binding mismatch");
        }
        let mut state = *bindings;
        for &key in self.steps() {
            b.charge(4)?;
            let rule = equation(key)?;
            let out = reg
                .execute(key, &state, id)?
                .map_err(|_| "invalid transformation")?;
            let expected = reference(rule, &state, env)?;
            if !rule.dimensions_match()
                || !rule.output.valid(expected)
                || out.distance(expected)? > 1e-12 * expected.magnitude().max(1.)
            {
                return Err("reference mismatch");
            }
            state.put(rule.output, out)?;
        }
        state.get(self.target).ok_or("unresolved target")
    }
}
// Separate formulas, using the role sequence from the fixed catalog.
fn reference(q: &Equation, s: &State, e: &Environment) -> Result<Value> {
    let scalar = |f| match s.get(f) {
        Some(Scalar(x)) => Ok(x),
        _ => Err("scalar"),
    };
    let vector = |f| match s.get(f) {
        Some(Vector(x)) => Ok(x),
        _ => Err("vector"),
    };
    let scale = |V(a, b, c), m| Vector(V(a * m, b * m, c * m));
    // Rescale subnormal operands together before taking a reciprocal.
    // Overflow of a scaled numerator here implies an unrepresentable quotient.
    let divide = |v: V, m: f64| {
        if m.is_subnormal() {
            let factor = 2_f64.powi(52);
            scale(v * factor, (m * factor).recip())
        } else {
            scale(v, m.recip())
        }
    };
    let norm = |V(a, b, c): V| a.hypot(b).hypot(c);
    Ok(match q.key.0 {
        1 => Scalar(std::f64::consts::TAU * scalar(Radius)?.powi(3) / 1.5),
        2 => Scalar(scalar(Mass)? / scalar(Volume)?),
        3 => scale(vector(Velocity)?, scalar(Mass)?),
        4 => divide(vector(Momentum)?, scalar(Mass)?),
        5 => Scalar(norm(vector(Velocity)?)),
        6 => Scalar(norm(vector(Velocity)?).powi(2) * (scalar(Mass)? * 0.5)),
        7 => Scalar((0.5 * norm(vector(Momentum)?).powi(2)) / scalar(Mass)?),
        8 => scale(vector(Acceleration)?, scalar(Mass)?),
        9 => divide(vector(Force)?, scalar(Mass)?),
        10 => Scalar(
            e.physical.gravity.ok_or("missing gravity")? * scalar(Mass)? / scalar(Radius)?.powi(2),
        ),
        11 => Scalar(scalar(WaveSpeed)? / scalar(Frequency)?),
        _ => return Err("unknown rule"),
    })
}
pub struct SearchResult {
    pub verdict: SearchVerdict,
    pub plans: Vec<Plan>,
    pub expanded: usize,
    pub duplicate: usize,
    pub peak_bytes: usize,
    pub truncated: bool,
    pub indexed: usize,
    pub considered: usize,
    pub validated: usize,
    pub canonical_work: usize,
    pub expansion_work: usize,
    pub validation_work: usize,
    pub conflict: bool,
}
#[derive(Clone, Copy)]
struct Node {
    state: State,
    plan: Plan,
    used: u16,
}
impl Registry {
    pub fn search(
        &self,
        input: &State,
        id: EnvId,
        target: Field,
        method: Search,
        b: &mut Budget,
    ) -> Result<SearchResult> {
        self.search_from(input, id, target, method, b, 0)
    }
    pub(crate) fn search_from(
        &self,
        input: &State,
        id: EnvId,
        target: Field,
        method: Search,
        b: &mut Budget,
        offset: usize,
    ) -> Result<SearchResult> {
        if offset >= RULES.len() {
            return Err("search offset");
        }
        let initial = b.remaining();
        let env = self.environment(id)?;
        if env.physical.units != input.units() {
            return Err("units");
        }
        let mut incoming = [0u16; 16];
        let mut incident = [0u16; 16];
        let mut index_work = 0;
        if method != Search::Scan {
            for (i, q) in RULES.iter().enumerate() {
                let cost = 1 + q.inputs.len();
                b.charge(cost)?;
                index_work += cost;
                incoming[q.output as usize] |= 1 << i;
                for &f in q.inputs {
                    incident[f as usize] |= 1 << i;
                }
            }
        }
        let mut wanted = target.bit();
        let mut allowed = 0;
        // Reverse reachability ignores applicability only while identifying candidates.
        let mut visited_fields = 0;
        while wanted & !visited_fields != 0 {
            let f = (wanted & !visited_fields).trailing_zeros() as usize;
            visited_fields |= 1 << f;
            if input.mask() & (1 << f) != 0 {
                continue;
            }
            let mut producers = incoming[f];
            if method == Search::Scan {
                for (i, q) in RULES.iter().enumerate() {
                    b.charge(1)?;
                    if q.output as usize == f {
                        producers |= 1 << i;
                    }
                }
            }
            allowed |= producers;
            while producers != 0 {
                b.charge(1)?;
                wanted |= RULES[producers.trailing_zeros() as usize].mask();
                producers &= producers - 1;
            }
        }
        let relevant = allowed;
        if method != Search::Backward {
            allowed = u16::MAX;
        }
        let plan = Plan {
            context: self.export(id)?,
            object: input.object(),
            variables: input.mask(),
            target,
            keys: [EMPTY; DEPTH_LIMIT],
            len: 0,
        };
        let mut queue = buffer(STATES)?;
        queue.push(Node {
            state: *input,
            plan,
            used: 0,
        });
        let mut report = SearchResult {
            verdict: SearchVerdict::Cutoff,
            plans: buffer(DERIVATION_LIMIT)?,
            duplicate: 0,
            expanded: 0,
            truncated: false,
            peak_bytes: 32 * 8
                + queue.capacity() * size_of::<Node>()
                + DERIVATION_LIMIT * size_of::<Plan>()
                + 64,
            indexed: index_work,
            considered: 0,
            validated: 0,
            canonical_work: 0,
            expansion_work: 0,
            validation_work: 0,
            conflict: false,
        };
        let mut reason = None;
        let mut missing = 0;
        let mut first: Option<Value> = None;
        let mut possible = input.mask();
        let mut seen = [0u64; 32];
        seen[0] = 1;
        while report.expanded < queue.len() {
            b.charge(1)?;
            let node = queue[report.expanded];
            report.expanded += 1;
            let state = node.state;
            if state.get(target).is_some() {
                // Remove operations not feeding the target. Preserve ordered input roles.
                let before = b.remaining();
                let mut need = target.bit();
                let mut p = plan;
                let mut path = [EMPTY; DEPTH_LIMIT];
                let mut pos = DEPTH_LIMIT;
                for &key in node.plan.steps().iter().rev() {
                    b.charge(1)?;
                    let q = equation(key)?;
                    if q.output.bit() & need != 0 {
                        pos -= 1;
                        path[pos] = key;
                        need |= q.mask();
                    }
                }
                p.len = DEPTH_LIMIT - pos;
                p.keys[..p.len].copy_from_slice(&path[pos..]);
                b.charge(1 + report.plans.len())?;
                report.canonical_work += before - b.remaining();
                if !report.plans.contains(&p) {
                    if report.plans.len() >= DERIVATION_LIMIT {
                        report.truncated = true;
                        break;
                    }
                    let before = b.remaining();
                    let value = p.run(self, id, input, b)?;
                    if let Some(previous) = first {
                        b.charge(1)?;
                        report.conflict |= value.distance(previous)?
                            > env.numerical.tolerance * previous.magnitude().max(1.);
                    } else {
                        first = Some(value);
                    }
                    report.validation_work += before - b.remaining();
                    if value != state.get(target).ok_or("unbound")? {
                        return Err("incoherent plan");
                    }
                    report.validated += p.len;
                    report.plans.push(p);
                }
                continue;
            }
            let mut candidates = allowed & 0x7ff;
            if method != Search::Scan {
                let mut mask = 0;
                for f in FIELDS {
                    if state.get(f).is_some() {
                        b.charge(1)?;
                        mask |= incident[f as usize];
                    }
                }
                candidates &= mask;
            }
            while candidates != 0 {
                let suffix = candidates & (u16::MAX << offset);
                let i = if suffix == 0 { candidates } else { suffix }.trailing_zeros() as usize;
                candidates &= !(1 << i);
                b.charge(1)?;
                report.considered += 1;
                let q = &RULES[i];
                if q.output.bit() & state.mask() != 0 || q.mask() & state.mask() != q.mask() {
                    continue;
                }
                if node.plan.len == DEPTH_LIMIT {
                    report.truncated = true;
                    continue;
                }
                let used = node.used | (1 << i);
                let slot = &mut seen[usize::from(used) / 64];
                let bit = 1u64 << (used % 64);
                b.charge(1)?;
                if *slot & bit != 0 {
                    report.duplicate += 1;
                    continue;
                }
                b.charge(3)?;
                let out = match self.execute(q.key, &state, id)? {
                    Ok(v) => v,
                    Err(d) => {
                        if relevant & (1 << i) != 0 {
                            reason = Some(d)
                        }
                        continue;
                    }
                };
                let mut next = node;
                next.state.put(q.output, out)?;
                next.used = used;
                next.plan.keys[next.plan.len] = q.key;
                next.plan.len += 1;
                if queue.len() == STATES {
                    report.truncated = true;
                    break;
                }
                *slot |= bit;
                possible |= q.output.bit();
                queue.push(next)
            }
        }
        for (i, q) in RULES.iter().enumerate() {
            if relevant & (1 << i) != 0 {
                missing |= q.mask() & !possible;
            }
        }
        report.verdict = if !report.plans.is_empty() {
            SearchVerdict::Found
        } else if report.truncated {
            SearchVerdict::Cutoff
        } else if relevant == 0 {
            SearchVerdict::Impossible
        } else if let Some(d) = reason {
            SearchVerdict::Context(d)
        } else {
            if target == Velocity
                && input.get(Momentum).is_none()
                && matches!(input.get(Speed),Some(Scalar(x)) if x>0.)
                && env.physical.model == Some(Model::Classical)
            {
                SearchVerdict::Underdetermined
            } else {
                SearchVerdict::Missing(missing)
            }
        };
        report.expansion_work = (initial - b.remaining())
            .checked_sub(report.indexed + report.canonical_work + report.validation_work)
            .ok_or("planner accounting")?;
        Ok(report)
    }
}

impl Plan {
    /// Reconstruct only a connected typed path. No authority or numeric answer is imported.
    pub(crate) fn restore(
        context: Portable,
        bindings: &State,
        target: Field,
        path: &[Key],
    ) -> Result<Self> {
        if path.is_empty()
            || path.len() > DEPTH_LIMIT
            || context.decode()?.physical.units != bindings.units()
        {
            return Err("plan bounds");
        }
        let mut need = target.bit();
        for &key in path.iter().rev() {
            let rule = equation(key)?;
            if need & rule.output.bit() == 0 || !rule.dimensions_match() {
                return Err("plan ancestry");
            }
            need = (need & !rule.output.bit()) | rule.mask();
        }
        if need != bindings.mask() {
            return Err("plan prerequisites");
        }
        let mut keys = [EMPTY; DEPTH_LIMIT];
        keys[..path.len()].copy_from_slice(path);
        Ok(Self {
            context,
            object: bindings.object(),
            variables: need,
            target,
            len: path.len(),
            keys,
        })
    }
}
