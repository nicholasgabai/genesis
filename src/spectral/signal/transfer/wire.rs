//! Schema 1. Parent references point backwards into the ordered dataset dictionary.
use super::*;
const LIMIT: usize = ACTIVE * (8 * N_MAX + 512);
struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let (v, tail) = self.0.split_first_chunk().ok_or("truncated")?;
        self.0 = tail;
        Ok(*v)
    }
    fn byte(&mut self) -> Result<u8> {
        Ok(self.take::<1>()?[0])
    }
    fn number(&mut self) -> Result<u64> {
        Ok(u64::from_be_bytes(self.take()?))
    }
    fn real(&mut self) -> Result<f64> {
        finite(f64::from_bits(self.number()?))
    }
    fn dataset(&mut self) -> Result<Dataset> {
        Ok(Dataset(self.number()?, u32::from_be_bytes(self.take()?)))
    }
}
fn put(v: &mut Vec<u8>, d: Dataset) {
    v.extend(d.0.to_be_bytes());
    v.extend(d.1.to_be_bytes())
}
impl Lab {
    pub fn export_bytes(&mut self, h: Handle) -> Result<Vec<u8>> {
        self.get(h)?;
        let rows = &self.signals[..=h.slot];
        let n = rows.iter().map(|s| s.samples.len()).sum::<usize>();
        self.meter.charge_samples(n + rows.len())?;
        let mut out = buffer(8 * n + 512 * rows.len())?;
        out.extend(b"GLB\x01");
        out.push(rows.len() as u8);
        for s in rows {
            self.meter.check()?;
            out.extend(s.namespace);
            put(&mut out, s.key());
            out.push(s.source.len() as u8);
            out.extend(s.source.as_bytes());
            out.extend(s.content.encode()?);
            if let Some(e) = &s.derived {
                out.push(e.version.0 as u8);
                out.push(e.version.1 as u8);
                out.extend(e.occurrence.to_be_bytes());
                for i in 0..2 {
                    out.extend(e.origins[i]);
                    put(&mut out, e.parents[i])
                }
                match e.operation {
                    Operation::Weighted(p, q) => {
                        out.extend(p.to_be_bytes());
                        out.extend(q.to_be_bytes())
                    }
                    Operation::ShiftAdd(k) => out.extend((k as u64).to_be_bytes()),
                    _ => (),
                }
                out.extend(e.error.to_be_bytes());
                out.extend((e.work as u64).to_be_bytes());
            } else {
                out.push(0)
            }
        }
        Ok(out)
    }
    /// Expected bytes must come from an independent trusted channel.
    pub fn import_bytes(
        &mut self,
        expected: &[u8],
        data: &[u8],
        sources: &[&'static str],
        mut cancel: impl FnMut() -> bool,
    ) -> Result<Handle> {
        if self.count() != 0
            || self.registry.environments().next().is_some()
            || data.len() > LIMIT
            || sources.len() > ACTIVE
        {
            return Err("receiver limits");
        }
        self.meter.charge_samples(data.len().div_ceil(8))?;
        if data != expected {
            return Err("manifest mismatch");
        }
        let mut stage = Self::new(self.max, Meter::default())?;
        std::mem::swap(&mut self.meter, &mut stage.meter);
        let result = stage.read_bundle(data, sources, &mut cancel);
        if result.is_ok() {
            stage.namespace = self.namespace;
            *self = stage
        } else {
            std::mem::swap(&mut self.meter, &mut stage.meter)
        }
        result
    }
    fn read_bundle(
        &mut self,
        data: &[u8],
        sources: &[&'static str],
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<Handle> {
        let mut r = Reader(data);
        if &r.take::<4>()? != b"GLB\x01" {
            return Err("schema");
        }
        let count = r.byte()? as usize;
        if count == 0 || count > ACTIVE {
            return Err("rows");
        }
        for _ in 0..count {
            if cancel() {
                return Err("cancelled");
            }
            self.namespace = r.take()?;
            let key = r.dataset()?;
            let len = r.byte()? as usize;
            let (name, tail) = r.0.split_at_checked(len).ok_or("source")?;
            r.0 = tail;
            if &r.take::<5>()? != b"GDS\x01\x01" {
                return Err("content schema");
            }
            let n = u32::from_be_bytes(r.take()?) as usize;
            self.preflight(key, n)?;
            self.meter.charge_samples(n)?;
            let kind = match r.byte()? {
                1 => Kind::Pattern,
                2 => Kind::Measurement,
                _ => return Err("kind"),
            };
            let dimension = r.take::<3>()?.map(|v| v as i8);
            let present = r.byte()?;
            let rate = r.real()?;
            let meta = Metadata {
                kind,
                dimension,
                rate: (present == 1).then_some(rate),
                origin: i64::from_be_bytes(r.take()?),
            };
            let env = self.intern(Portable::from_bytes(r.take()?)?.decode()?)?;
            let mut samples = buffer(n)?;
            for _ in 0..n {
                samples.push(r.real()?)
            }
            let id = r.byte()?;
            if id == 0 {
                let source = sources
                    .iter()
                    .find(|s| s.as_bytes() == name)
                    .ok_or("unknown source")?;
                self.insert(key, env, meta, &samples, source)?;
            } else {
                if r.byte()? != 1 {
                    return Err("operation version");
                }
                let occurrence = r.number()?;
                let mut parent = || {
                    let ns = r.take::<16>()?;
                    let k = r.dataset()?;
                    self.signals
                        .iter()
                        .find(|s| s.namespace == ns && s.key() == k)
                        .map(|s| s.handle)
                        .ok_or("parent")
                };
                let a = parent()?;
                let b = parent()?;
                use Operation::*;
                let op = match id {
                    1 => Add,
                    2 => Subtract,
                    3 => Weighted(r.real()?, r.real()?),
                    4 => Multiply,
                    5 => ShiftAdd(usize::try_from(r.number()?).map_err(|_| "shift")?),
                    6 => Correlation,
                    7 => Convolution,
                    _ => return Err("operation"),
                };
                r.real()?;
                r.number()?;
                self.interact(occurrence, key, a, b, op)?;
            }
        }
        let h = self.signals.last().ok_or("empty")?.handle;
        if !r.0.is_empty() || self.export_bytes(h)? != data {
            return Err("noncanonical or incorrect replay");
        }
        if cancel() {
            return Err("cancelled");
        }
        self.meter.check()?;
        Ok(h)
    }
}
