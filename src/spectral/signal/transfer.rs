use super::*;
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub descriptor: SpectralIdentity,
    pub source: &'static str,
    pub evidence: Option<Evidence>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Bundle {
    pub schema: u16,
    pub rows: Vec<Row>,
}
pub struct Manifest(Bundle);
impl Signal {
    fn row(&self) -> Row {
        Row {
            descriptor: self.representation(),
            source: self.source,
            evidence: self.evidence(),
        }
    }
}
impl Lab {
    /// Publication order is topological. Include the prefix so validation costs replay exactly.
    pub fn send(&mut self, h: Handle) -> Result<(Manifest, Bundle)> {
        self.get(h)?;
        let mut rows = buffer(h.slot + 1)?;
        let mut expected = buffer(h.slot + 1)?;
        self.meter.charge_samples(h.slot + 1)?;
        for s in &self.signals[..=h.slot] {
            rows.push(s.row());
            expected.push(s.row());
        }
        Ok((
            Manifest(Bundle {
                schema: 1,
                rows: expected,
            }),
            Bundle { schema: 1, rows },
        ))
    }
    /// The manifest travels independently from the candidate bundle.
    pub fn receive(
        &mut self,
        expected: &Manifest,
        b: &Bundle,
        mut cancelled: impl FnMut() -> bool,
    ) -> Result<Handle> {
        if self.count() != 0 || self.registry.environments().next().is_some() {
            return Err("receiver must be pristine");
        }
        self.meter.check()?;
        if b.schema != 1
            || b.rows.is_empty()
            || b.rows.len() > ACTIVE
            || b.rows.len() != expected.0.rows.len()
        {
            return Err("transfer header");
        }
        let mut stage = Lab::new(self.max, Meter::default())?;
        let receiver_namespace = self.namespace;
        std::mem::swap(&mut stage.meter, &mut self.meter);
        let result = stage.replay(expected, b, &mut cancelled);
        if result.is_ok() {
            stage.namespace = receiver_namespace;
            *self = stage;
        } else {
            std::mem::swap(&mut stage.meter, &mut self.meter)
        }
        result
    }
    fn replay(
        &mut self,
        expected: &Manifest,
        b: &Bundle,
        cancelled: &mut impl FnMut() -> bool,
    ) -> Result<Handle> {
        let mut last = None;
        for (row, want) in b.rows.iter().zip(&expected.0.rows) {
            if cancelled() {
                return Err("cancelled");
            }
            let d = &row.descriptor;
            let c = &d.content;
            if d.count > self.max || c.samples.len() != d.count || row.source.len() > 128 {
                return Err("transfer size");
            }
            self.meter.charge_samples(8 * d.count + 1)?;
            if row != want {
                return Err("manifest mismatch");
            }
            self.namespace = d.namespace;
            let env = self.intern(c.environment.decode()?)?;
            let h = if let Some(e) = &row.evidence {
                let resolve = |i: usize| {
                    self.signals
                        .iter()
                        .find(|s| s.key() == e.parents[i] && s.namespace == e.origins[i])
                        .map(|s| s.handle)
                        .ok_or("unresolved parent")
                };
                self.interact(
                    e.occurrence,
                    d.parent,
                    resolve(0)?,
                    resolve(1)?,
                    e.operation,
                )?
            } else {
                self.insert(d.parent, env, c.metadata, &c.samples, row.source)?
            };
            if self.get(h)?.row() != *row {
                return Err("replay mismatch");
            }
            last = Some(h)
        }
        if cancelled() {
            return Err("cancelled");
        }
        self.meter.check()?;
        last.ok_or("empty bundle")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_and_stale() {
        let mut lab = Lab::new(4, Meter::default()).unwrap();
        let id = lab
            .intern(Environment::classical(crate::kernel::Units::Normalized))
            .unwrap();
        let mut a = lab
            .insert(Dataset(1, 1), id, Metadata::pattern(), &[1.; 4], "a")
            .unwrap();
        let b = lab
            .insert(Dataset(2, 1), id, Metadata::pattern(), &[1.; 4], "b")
            .unwrap();
        assert!(Rc::ptr_eq(
            &lab.get(a).unwrap().samples,
            &lab.get(b).unwrap().samples
        ));
        a.key.1 += 1;
        assert!(lab.get(a).is_err());
        a = b;
        a.owner += 1;
        assert!(lab.get(a).is_err());
        let z = lab
            .interact(2, Dataset(3, 2), b, lab.signals[0].handle, Operation::Add)
            .unwrap();
        let (_, mut bundle) = lab.send(z).unwrap();
        bundle.rows[2].evidence.as_mut().unwrap().parents[0] = z.key;
        let mut r = Lab::new(4, Meter::default()).unwrap();
        assert!(
            r.receive(&Manifest(bundle.clone()), &bundle, || false)
                .is_err()
        );
        assert_eq!(r.count(), 0);
    }
}

mod wire;
