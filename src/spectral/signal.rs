use super::*;
use crate::universe::{Progress, Stage};
use std::{
    io::Read,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};
mod transfer;
pub use transfer::*;
static OWNER: AtomicU64 = AtomicU64::new(1);

use crate::{
    Result, buffer, finite,
    knowledge::{EnvId, Environment, Key, Model, Portable, Registry},
    positive,
};
use std::f64::consts::TAU;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dataset(pub u64, pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handle {
    owner: u64,
    slot: usize,
    pub(super) key: Dataset,
    pub(super) env: EnvId,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Pattern,
    Measurement,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metadata {
    pub rate: Option<f64>,
    pub kind: Kind,
    pub dimension: [i8; 3],
    pub origin: i64,
}
impl Metadata {
    pub fn pattern() -> Self {
        Self {
            rate: Some(256.),
            kind: Kind::Pattern,
            dimension: [0; 3],
            origin: 0,
        }
    }
    fn validate(self) -> Result<()> {
        if let Some(f) = self.rate {
            positive(f)?;
        }
        if self.kind == Kind::Pattern && self.dimension != [0; 3] {
            return Err("informational dimension");
        }
        Ok(())
    }
    pub fn compatible(self, other: Self) -> Result<()> {
        if self.rate.is_none() || other.rate.is_none() {
            return Err("missing sampling");
        }
        if self.kind != other.kind {
            return Err("semantic type");
        }
        if self.dimension != other.dimension {
            return Err("unit mismatch");
        }
        if self.rate != other.rate || self.origin != other.origin {
            return Err("sampling alignment");
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Operation {
    Add,
    Subtract,
    Weighted(f64, f64),
    Multiply,
    ShiftAdd(usize),
    Correlation,
    Convolution,
}
#[derive(Debug)]
pub struct Definition {
    pub key: Key,
    pub name: &'static str,
    pub product: bool,
    pub reference: &'static str,
}
pub static SPECTRAL: [Definition; 7] = [
    Definition {
        key: Key(1, 1),
        name: "sum",
        product: false,
        reference: "sample sum",
    },
    Definition {
        key: Key(2, 1),
        name: "difference",
        product: false,
        reference: "sample difference",
    },
    Definition {
        key: Key(3, 1),
        name: "weighted",
        product: false,
        reference: "sample weighted sum",
    },
    Definition {
        key: Key(4, 1),
        name: "product",
        product: true,
        reference: "spectral circular convolution/N",
    },
    Definition {
        key: Key(5, 1),
        name: "shift-add",
        product: false,
        reference: "sample circular shift plus sum",
    },
    Definition {
        key: Key(6, 1),
        name: "correlation",
        product: true,
        reference: "direct lag sum",
    },
    Definition {
        key: Key(7, 1),
        name: "convolution",
        product: true,
        reference: "direct circular convolution",
    },
];
impl Operation {
    pub fn definition(self) -> &'static Definition {
        use Operation::*;
        &SPECTRAL[match self {
            Add => 0,
            Subtract => 1,
            Weighted(..) => 2,
            Multiply => 3,
            ShiftAdd(_) => 4,
            Correlation => 5,
            Convolution => 6,
        }]
    }
}
#[derive(Debug, Clone)]
pub struct Content {
    pub environment: Portable,
    pub metadata: Metadata,
    samples: Rc<Vec<f64>>,
}
impl PartialEq for Content {
    fn eq(&self, b: &Self) -> bool {
        self.environment == b.environment
            && self.metadata == b.metadata
            && (Rc::ptr_eq(&self.samples, &b.samples)
                || (self.samples.len() == b.samples.len()
                    && self
                        .samples
                        .iter()
                        .zip(b.samples.iter())
                        .all(|(x, y)| x.to_bits() == y.to_bits())))
    }
}
impl Content {
    pub fn encode(&self) -> Result<Vec<u8>> {
        self.metadata.validate()?;
        self.environment.decode()?;
        let mut v = buffer(96 + self.samples.len() * 8)?;
        v.extend(b"GDS\x01\x01");
        v.extend((self.samples.len() as u32).to_be_bytes());
        v.push(match self.metadata.kind {
            Kind::Pattern => 1,
            Kind::Measurement => 2,
        });
        v.extend(self.metadata.dimension.map(|x| x as u8));
        v.push(self.metadata.rate.is_some() as u8);
        v.extend(self.metadata.rate.unwrap_or(0.).to_be_bytes());
        v.extend(self.metadata.origin.to_be_bytes());
        v.extend(self.environment.bytes());
        for &x in self.samples.iter() {
            v.extend(finite(x)?.to_be_bytes())
        }
        Ok(v)
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Evidence {
    pub namespace: [u8; 16],
    pub version: Key,
    pub origins: [[u8; 16]; 2],
    pub inputs: [Content; 2],
    pub result: Content,
    pub occurrence: u64,
    pub parents: [Dataset; 2],
    pub output: Dataset,
    pub operation: Operation,
    pub environment: Portable,
    pub metadata: Metadata,
    pub error: f64,
    pub work: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Representation {
    OrderedReal,
    FullComplex,
}
#[derive(Debug, Clone, PartialEq)]
pub struct SpectralIdentity {
    pub namespace: [u8; 16],
    pub content: Content,
    pub parent: Dataset,
    pub transform: Key,
    pub count: usize,
    pub from: Representation,
    pub to: Representation,
}
pub struct Signal {
    handle: Handle,
    metadata: Metadata,
    content: Content,
    namespace: [u8; 16],
    samples: Rc<Vec<f64>>,
    bins: Vec<C>,
    source: &'static str,
    derived: Option<Evidence>,
}
impl Signal {
    pub fn representation(&self) -> SpectralIdentity {
        SpectralIdentity {
            parent: self.key(),
            namespace: self.namespace,
            content: self.content.clone(),
            transform: Key(1, 1),
            count: self.samples.len(),
            from: Representation::OrderedReal,
            to: Representation::FullComplex,
        }
    }
    pub fn samples(&self) -> &[f64] {
        &self.samples
    }
    pub fn spectrum(&self) -> &[C] {
        &self.bins
    }
    pub fn metadata(&self) -> Metadata {
        self.metadata
    }
    pub fn key(&self) -> Dataset {
        self.handle.key
    }
    pub fn evidence(&self) -> Option<Evidence> {
        self.derived.clone()
    }
    pub fn source(&self) -> &'static str {
        self.source
    }
    pub fn bytes(&self) -> usize {
        self.samples.capacity() * 8 + self.bins.capacity() * 16
    }
}
impl Registry {
    pub fn spectral_rule(&self, env: EnvId, key: Key) -> Result<&'static Definition> {
        self.environment(env)?;
        SPECTRAL
            .iter()
            .find(|d| d.key == key)
            .ok_or("unknown spectral operation")
    }
    fn spectral_domain(
        &self,
        a: &Signal,
        b: &Signal,
        op: Operation,
    ) -> Result<(Environment, Metadata)> {
        let env = *self.environment(a.handle.env)?;
        let other = self.environment(b.handle.env)?;
        if a.handle == b.handle {
            return Err("distinct parents required");
        }
        if env != *other {
            return Err("environment mismatch");
        }
        if a.samples.len() != b.samples.len() {
            return Err("shape");
        }
        a.metadata.compatible(b.metadata)?;
        let mut out = a.metadata;
        if out.kind == Kind::Measurement && env.physical.model != Some(Model::Classical) {
            return Err("unsupported physical context");
        }
        if self
            .spectral_rule(a.handle.env, op.definition().key)?
            .product
        {
            for d in &mut out.dimension {
                *d = d.checked_mul(2).ok_or("dimension overflow")?
            }
        }
        if let Operation::Weighted(x, y) = op {
            finite(x)?;
            finite(y)?;
        }
        if let Operation::ShiftAdd(k) = op
            && k >= a.samples.len()
        {
            return Err("shift range");
        }
        Ok((env, out))
    }
}
pub struct Lab {
    pub(crate) lazy: bool,

    pub(crate) progress: Progress,
    owner: u64,
    namespace: [u8; 16],
    pub(crate) registry: Registry,
    pub(super) signals: Vec<Signal>,
    pub(super) fft: Transform,
    pub(super) input: Vec<C>,
    reference: Vec<C>,
    pub(crate) meter: Meter,
    max: usize,
    records: usize,
    attempted_error: Option<f64>,
}
impl Lab {
    pub fn new(max: usize, meter: Meter) -> Result<Self> {
        meter.check()?;
        let fft = Transform::new(max)?;
        let mut namespace = [0; 16];
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut namespace))
            .map_err(|_| "namespace unavailable")?;
        let lab = Self {
            lazy: false,
            progress: Progress::default(),
            namespace,
            owner: OWNER
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |x| x.checked_add(1))
                .map_err(|_| "owner exhaustion")?,
            registry: Registry::new()?,
            signals: buffer(ACTIVE)?,
            fft,
            input: buffer(max)?,
            reference: buffer(max)?,
            meter,
            max,
            records: 0,
            attempted_error: None,
        };
        allocation(lab.stored(), lab.scratch(), 0)?;
        Ok(lab)
    }
    pub fn intern(&mut self, e: Environment) -> Result<EnvId> {
        self.registry.intern(e)
    }
    pub fn canonical(&self, id: EnvId) -> Result<Portable> {
        self.registry.export(id)
    }
    pub fn costs(&self) -> Costs {
        self.meter.costs()
    }
    pub fn cancel(&mut self) {
        self.meter.cancel()
    }
    pub fn count(&self) -> usize {
        self.signals.len()
    }
    fn stored(&self) -> usize {
        self.registry.bytes()
            + self.signals.capacity() * size_of::<Signal>()
            + self
                .signals
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    s.bins.capacity() * 16
                        + if self.signals[..i]
                            .iter()
                            .any(|t| Rc::ptr_eq(&s.samples, &t.samples))
                        {
                            0
                        } else {
                            s.samples.capacity() * 8 + 40
                        }
                })
                .sum::<usize>()
    }
    pub fn scratch(&self) -> usize {
        self.fft.bytes() + (self.input.capacity() + self.reference.capacity()) * 16
    }
    pub fn bytes(&self) -> usize {
        self.stored() + self.scratch()
    }
    pub fn get(&self, h: Handle) -> Result<&Signal> {
        if h.owner != self.owner {
            return Err("foreign laboratory");
        }
        self.registry.environment(h.env)?;
        find(&self.signals, h)
    }
    fn preflight(&self, key: Dataset, n: usize) -> Result<()> {
        self.meter.check()?;
        if key.1 == 0 || self.signals.iter().any(|s| s.key() == key) {
            return Err("dataset identity");
        }
        if n > self.max || !n.is_power_of_two() {
            return Err("dataset length");
        }
        if self.signals.len() >= ACTIVE {
            return Err("budget: datasets");
        }
        let coeff = self
            .signals
            .iter()
            .map(|s| s.bins.capacity())
            .sum::<usize>()
            + n;
        allocation(self.stored() + n * 24, self.scratch(), coeff)
    }
    fn publish(
        &mut self,
        h: Handle,
        metadata: Metadata,
        samples: Rc<Vec<f64>>,
        source: &'static str,
        derived: Option<Evidence>,
        ceiling: usize,
    ) -> Result<Handle> {
        let mut bins = Vec::new();
        if derived.is_some() || !self.lazy {
            bins = buffer(samples.len())?;
            bins.extend_from_slice(self.fft.last());
        }
        let content = Content {
            environment: self.canonical(h.env)?,
            metadata,
            samples: samples.clone(),
        };
        let has_record = derived.is_some();
        let item = Signal {
            content,
            namespace: self.namespace,
            handle: h,
            metadata,
            samples,
            bins,
            source,
            derived,
        };
        allocation(
            self.stored() + item.bytes(),
            self.scratch(),
            self.signals
                .iter()
                .map(|s| s.bins.capacity())
                .sum::<usize>()
                + item.bins.capacity(),
        )?;
        self.meter.check()?;
        if self
            .bytes()
            .checked_add(item.bytes() + 40)
            .is_none_or(|x| x > ceiling)
        {
            return Err("budget: local memory");
        }
        if has_record {
            self.progress.enter(Stage::Publication)?;
        }
        self.signals.push(item);
        self.records += usize::from(has_record);
        Ok(h)
    }
    fn share(&mut self, samples: Vec<f64>) -> Result<Rc<Vec<f64>>> {
        for s in &self.signals {
            if s.samples.len() == samples.len() {
                self.meter.charge_samples(1)?;
                if s.samples[0].to_bits() != samples[0].to_bits() {
                    continue;
                }
                self.meter.charge_samples(samples.len() - 1)?;
                if s.samples
                    .iter()
                    .zip(&samples)
                    .skip(1)
                    .all(|(x, y)| x.to_bits() == y.to_bits())
                {
                    return Ok(s.samples.clone());
                }
            }
        }
        Ok(Rc::new(samples))
    }
    pub fn insert(
        &mut self,
        key: Dataset,
        env: EnvId,
        meta: Metadata,
        samples: &[f64],
        source: &'static str,
    ) -> Result<Handle> {
        self.registry.environment(env)?;
        meta.validate()?;
        self.preflight(key, samples.len())?;
        if source.is_empty() || source.len() > 128 {
            return Err("provenance");
        }
        self.meter.charge(0, 0, 0, samples.len())?;
        if self.lazy {
            for &x in samples {
                finite(x)?;
            }
        } else {
            self.input.clear();
            self.input.extend(samples.iter().map(|&x| C(x, 0.)));
            self.fft
                .apply(&self.input, Method::Fft, false, &mut self.meter)?;
        }
        let mut original = buffer(samples.len())?;
        original.extend_from_slice(samples);
        let original = self.share(original)?;
        self.publish(
            Handle {
                owner: self.owner,
                slot: self.count(),
                key,
                env,
            },
            meta,
            original,
            source,
            None,
            usize::MAX,
        )
    }
    pub fn attempted_error(&self) -> Option<f64> {
        self.attempted_error
    }
    pub fn interact(
        &mut self,
        occurrence: u64,
        key: Dataset,
        left: Handle,
        right: Handle,
        op: Operation,
    ) -> Result<Handle> {
        self.interact_capped(occurrence, key, left, right, op, usize::MAX)
    }
    pub(crate) fn interact_capped(
        &mut self,
        occurrence: u64,
        key: Dataset,
        left: Handle,
        right: Handle,
        op: Operation,
        ceiling: usize,
    ) -> Result<Handle> {
        use Operation::*;
        self.attempted_error = None;
        self.get(left)?;
        self.get(right)?;
        self.registry.environment(left.env)?;
        self.registry.environment(right.env)?;
        let a = find(&self.signals, left)?;
        let b = find(&self.signals, right)?;
        let (env, metadata) = self.registry.spectral_domain(a, b, op)?;
        if a.bins.is_empty() || b.bins.is_empty() {
            return Err("unprepared");
        }
        let n = a.samples.len();
        self.preflight(key, n)?;
        if self.records >= RECORDS
            || self.signals.iter().any(|s| {
                s.derived
                    .as_ref()
                    .is_some_and(|e| e.occurrence == occurrence)
            })
        {
            return Err("evidence limit or duplicate occurrence");
        }
        let pairwise = op.definition().product;
        if pairwise && n > DFT_MAX {
            return Err("budget: direct verification length");
        }
        let work = self.meter.costs().work;
        self.meter
            .charge(0, 0, 0, 5 * n + if pairwise { n * n } else { 0 })?;
        self.input.clear();
        self.reference.clear();
        for i in 0..n {
            if pairwise || i % 512 == 0 {
                self.meter.check()?
            }
            let (x, y) = (a.samples[i], b.samples[i]);
            let (u, v) = (a.bins[i], b.bins[i]);
            let (value, reference) = match op {
                Add => (u + v, C(x + y, 0.)),
                Subtract => (u - v, C(x - y, 0.)),
                Weighted(p, q) => (u.scale(p) + v.scale(q), C(x * p + y * q, 0.)),
                ShiftAdd(k) => (
                    u + v * C::cis(-TAU * ((i * k) % n) as f64 / n as f64),
                    C(x + b.samples[(i + n - k) % n], 0.),
                ),
                Multiply => {
                    let mut z = C::default();
                    for j in 0..n {
                        z = z + a.bins[j] * b.bins[(i + n - j) % n]
                    }
                    (C(x * y, 0.), z.scale(1. / n as f64))
                }
                Correlation | Convolution => {
                    let mut sum = 0.;
                    for (j, &sample) in a.samples.iter().enumerate() {
                        let l = if op == Correlation {
                            (j + i) % n
                        } else {
                            (i + n - j) % n
                        };
                        sum += sample * b.samples[l]
                    }
                    (
                        if op == Correlation {
                            u.conj() * v
                        } else {
                            u * v
                        },
                        C(sum, 0.),
                    )
                }
            };
            self.input.push(value.check()?);
            self.progress.terms = self
                .progress
                .terms
                .checked_add(if pairwise { n } else { 1 })
                .ok_or("budget: terms")?;
            self.reference.push(reference.check()?);
        }
        let result = self
            .fft
            .apply(&self.input, Method::Fft, op != Multiply, &mut self.meter)?;
        self.progress.enter(Stage::Computation)?;
        let error = relative(&self.reference, result, 1.)?;
        self.progress.enter(Stage::Reference)?;
        self.attempted_error = Some(error);
        if error > env.numerical.tolerance {
            return Err("numerical validation failed");
        }
        let mut samples = buffer(n)?;
        if op == Multiply {
            samples.extend(self.input.iter().map(|z| z.0))
        } else {
            samples.extend(result.iter().map(|z| z.0));
            self.input.clear();
            self.input.extend(samples.iter().map(|&x| C(x, 0.)));
            self.fft
                .apply(&self.input, Method::Fft, false, &mut self.meter)?;
        }
        let origins = [a.namespace, b.namespace];
        let inputs = [a.content.clone(), b.content.clone()];
        let samples = self.share(samples)?;
        let record = Evidence {
            origins,
            inputs,
            namespace: self.namespace,
            version: op.definition().key,
            result: Content {
                environment: env.encode()?,
                metadata,
                samples: samples.clone(),
            },
            occurrence,
            parents: [left.key, right.key],
            output: key,
            operation: op,
            environment: env.encode()?,
            metadata,
            error,
            work: self.meter.costs().work - work,
        };
        self.publish(
            Handle {
                owner: self.owner,
                slot: self.count(),
                key,
                env: left.env,
            },
            metadata,
            samples,
            op.definition().name,
            Some(record),
            ceiling,
        )
    }
}
pub(super) fn find(signals: &[Signal], h: Handle) -> Result<&Signal> {
    signals
        .get(h.slot)
        .filter(|s| s.handle == h)
        .ok_or("unknown dataset")
}
impl Lab {
    pub(crate) fn namespace(&self) -> [u8; 16] {
        self.namespace
    }
    pub(crate) fn replay_namespace(&mut self, id: [u8; 16]) -> Result<()> {
        if self.count() != 0 {
            return Err("active namespace");
        }
        self.namespace = id;
        Ok(())
    }
    pub(crate) fn eligible(&self, a: Handle, b: Handle, op: Operation) -> Result<()> {
        self.registry
            .spectral_domain(self.get(a)?, self.get(b)?, op)
            .map(|_| ())
    }
    pub(crate) fn prepare(&mut self, h: Handle) -> Result<bool> {
        let s = self.get(h)?;
        if !s.bins.is_empty() {
            return Ok(false);
        }
        let n = s.samples.len();
        allocation(
            self.stored() + n * 16,
            self.scratch(),
            self.signals
                .iter()
                .map(|s| s.bins.capacity())
                .sum::<usize>()
                + n,
        )?;
        self.input.clear();
        self.input
            .extend(self.signals[h.slot].samples.iter().map(|&x| C(x, 0.)));
        let result = self
            .fft
            .apply(&self.input, Method::Fft, false, &mut self.meter)?;

        let mut bins = buffer(n)?;
        bins.extend_from_slice(result);
        self.meter.check()?;
        self.signals[h.slot].bins = bins;
        Ok(true)
    }
    pub(crate) fn evict(&mut self, h: Handle) -> Result<()> {
        self.get(h)?;
        self.signals[h.slot].bins = Vec::new();
        Ok(())
    }
    pub(crate) fn retained(&self) -> usize {
        self.signals.iter().map(|s| s.bins.capacity() * 16).sum()
    }
}
