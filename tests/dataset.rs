use genesis::{kernel::Units, knowledge::Environment, spectral::*};
fn lab() -> Lab {
    Lab::new(8, Meter::default()).unwrap()
}
fn make(g: f64, x: f64) -> (Lab, Handle) {
    let mut l = lab();
    let mut env = Environment::classical(Units::Normalized);
    env.physical.gravity = Some(g);
    let e = l.intern(env).unwrap();
    let a = l
        .insert(Dataset(1, 1), e, Metadata::pattern(), &[x; 4], "left")
        .unwrap();
    let b = l
        .insert(Dataset(2, 1), e, Metadata::pattern(), &[x + 1.; 4], "right")
        .unwrap();
    let z = l.interact(7, Dataset(3, 1), a, b, Operation::Add).unwrap();
    (l, z)
}
#[test]
fn identity() {
    let (mut a, h) = make(1., 1.);
    let r = a.get(h).unwrap().representation();
    for (g, x) in [(3., 4.), (1., 4.), (1., 1.)] {
        let (mut b, k) = make(g, x);
        assert!(b.get(h).is_err() && b.send(h).is_err() && a.send(k).is_err());
        assert!(b.interact(8, Dataset(4, 1), h, k, Operation::Add).is_err());
        let t = b.get(k).unwrap().representation();
        assert_ne!(r, t);
        assert_ne!(a.get(h).unwrap().evidence(), b.get(k).unwrap().evidence());
        assert_eq!(
            r.content.encode().unwrap() == t.content.encode().unwrap(),
            x == 1.
        );
    }
    drop(a);
    assert!(make(1., 1.).0.get(h).is_err());
    assert_ne!(make(1., 0.).0.send_first(), make(1., -0.).0.send_first());
}
trait First {
    fn send_first(&mut self) -> Vec<u8>;
}
impl First for Lab {
    fn send_first(&mut self) -> Vec<u8> {
        let e = self
            .intern(Environment::classical(Units::Normalized))
            .unwrap();
        let h = self
            .insert(Dataset(8, 1), e, Metadata::pattern(), &[0.], "test")
            .unwrap();
        self.send(h).unwrap().1.rows[0]
            .descriptor
            .content
            .encode()
            .unwrap()
    }
}
#[test]
fn substitutions() {
    let (mut a, h) = make(1., 1.);
    let (m, b) = a.send(h).unwrap();
    let (mut c, k) = make(3., 4.);
    let other = c.send(k).unwrap().1;
    for i in 0..14 {
        let mut t = b.clone();
        let e = t.rows[2].evidence.as_mut().unwrap();
        match i {
            0 => e.operation = Operation::Weighted(1., 1.),
            1 => e.parents.swap(0, 1),
            2 => e.parents[0] = e.output,
            3 => e.parents[1] = Dataset(99, 1),
            4 => e.version.1 += 1,
            5 => e.environment = other.rows[0].descriptor.content.environment,
            6 => t.rows[0].descriptor.namespace[0] ^= 1,
            7 => t.rows[0].descriptor.content = t.rows[1].descriptor.content.clone(),
            8 => t.rows[2].descriptor.transform.1 += 1,
            9 => t.rows[2].descriptor.parent = Dataset(1, 1),
            10 => t.schema = 2,
            11 => {
                t.rows.remove(0);
            }
            12 => e.occurrence += 1,
            _ => t = other.clone(),
        }
        let mut receiver = lab();
        assert!(receiver.receive(&m, &t, || false).is_err());
        assert_eq!(receiver.count(), 0);
    }
}
#[test]
fn replay_and_rollback() {
    let (mut a, h) = make(1., 1.);
    let (m, b) = a.send(h).unwrap();
    for at in 1..=4 {
        let mut i = 0;
        let mut r = lab();
        assert!(
            r.receive(&m, &b, || {
                i += 1;
                i == at
            })
            .is_err()
        );
        assert_eq!(r.count(), 0);
        let k = r.receive(&m, &b, || false).unwrap();
        assert_ne!(k, h);
        assert!(r.get(h).is_err());
        assert_eq!(r.get(k).unwrap().evidence(), a.get(h).unwrap().evidence());
        assert_eq!(
            r.get(k).unwrap().representation(),
            a.get(h).unwrap().representation()
        );
    }
    let mut r = Lab::new(8, Meter::new(100, std::time::Duration::from_secs(30))).unwrap();
    assert!(r.receive(&m, &b, || false).is_err());
    assert!(r.costs().work > 0);
    assert_eq!(r.count(), 0);
}
#[test]
fn portable_bytes() {
    let (mut a, h) = make(1., 1.);
    let bytes = a.export_bytes(h).unwrap();
    let sources = ["left", "right"];
    let mut dst = lab();
    for i in 0..bytes.len() {
        let mut bad = bytes.clone();
        bad[i] ^= 1;
        assert!(dst.import_bytes(&bytes, &bad, &sources, || false).is_err());
    }
    let mut bad = bytes.clone();
    let n = bad.len();
    bad[n - 17] ^= 1;
    assert!(dst.import_bytes(&bad, &bad, &sources, || false).is_err());
    assert!(dst.import_bytes(&bytes, &bytes, &sources, || true).is_err());
    assert_eq!(dst.count(), 0);
    let k = dst
        .import_bytes(&bytes, &bytes, &sources, || false)
        .unwrap();
    assert_eq!(bytes, dst.export_bytes(k).unwrap());
    assert!(dst.get(h).is_err());
}
