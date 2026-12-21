use genesis::{
    kernel::Units,
    knowledge::{Environment, Key, Registry},
    spectral::*,
};
use std::{
    f64::consts::{PI, TAU},
    time::Duration,
};
fn near(a: C, b: C) {
    assert!((a - b).abs() < 1e-10, "{a:?} {b:?}")
}
fn tx(x: &[C], method: Method, inv: bool) -> Vec<C> {
    Transform::new(x.len())
        .unwrap()
        .apply(x, method, inv, &mut Meter::default())
        .unwrap()
        .to_vec()
}
fn fft(x: &[C]) -> Vec<C> {
    tx(x, Method::Fft, false)
}
fn env() -> Environment {
    Environment::classical(Units::Normalized)
}
fn lab() -> (Lab, genesis::knowledge::EnvId) {
    let mut l = Lab::new(256, Meter::default()).unwrap();
    let id = l.intern(env()).unwrap();
    (l, id)
}
#[test]
fn arithmetic() {
    let a = C(3., 4.);
    let b = C(2., -1.);
    assert_eq!(a + b, C(5., 3.));
    assert_eq!(a - b, C(1., 5.));
    assert_eq!(a * b, C(10., 5.));
    assert_eq!(a.conj(), C(3., -4.));
    assert_eq!(a.scale(2.), C(6., 8.));
    assert_eq!(a.abs(), 5.);
    assert_eq!(a.square(), Ok(25.));
    assert_eq!(C::default().phase(), Ok(None));
    assert_eq!(C(0., 1.).phase(), Ok(Some(PI / 2.)));
    assert!(C(f64::INFINITY, 1.).phase().is_err());
    assert!(C(f64::MAX, 0.).square().is_err());
    assert!(C(1e-300, 1e-300).abs() > 0.);
}
#[test]
fn known_dft() {
    for method in [Method::Dft, Method::Fft] {
        assert_eq!(tx(&[C(2., -3.)], method, false), vec![C(2., -3.)]);
        let x = [C(0., 0.), C(1., 0.), C(0., 0.), C(0., 0.)];
        let expected = [C(1., 0.), C(0., -1.), C(-1., 0.), C(0., 1.)];
        for (a, b) in tx(&x, method, false).into_iter().zip(expected) {
            near(a, b)
        }
        for (a, b) in tx(&expected, method, true).into_iter().zip(x) {
            near(a, b)
        }
        let dc = tx(&[C(3., 0.); 8], method, false);
        near(dc[0], C(24., 0.));
        for &v in &dc[1..] {
            near(v, C::default())
        }
    }
    let odd = [C(1., 0.), C(0., 1.), C(2., 2.)];
    let a = tx(&odd, Method::Dft, false);
    assert!(relative(&odd, &tx(&a, Method::Dft, true), 1e-12).unwrap() < 1e-10)
}
#[test]
fn invariants() {
    let mut seed = 42u64;
    for n in [2, 8, 64, 256, 1024] {
        let x: Vec<_> = (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                C((seed >> 32) as f64 / 2147483648. - 1., 0.)
            })
            .collect();
        let a = fft(&x);
        let b = tx(&x, Method::Dft, false);
        assert!(relative(&a, &b, 1e-12).unwrap() < 1e-10);
        assert!(relative(&x, &tx(&a, Method::Fft, true), 1e-12).unwrap() < 1e-10);
        let energy = |v: &[C]| v.iter().map(|z| z.square().unwrap()).sum::<f64>();
        assert!((energy(&a) / n as f64 / energy(&x) - 1.).abs() < 1e-10);
        let mut y = x.clone();
        y.rotate_right(1);
        let shifted = fft(&y);
        let z = fft(&x
            .iter()
            .zip(&y)
            .map(|(&p, &q)| p.scale(2.) - q)
            .collect::<Vec<_>>());
        for k in 0..n {
            near(a[k], a[(n - k) % n].conj());
            near(shifted[k], a[k] * C::cis(-TAU * k as f64 / n as f64));
            near(z[k], a[k].scale(2.) - shifted[k])
        }
    }
}
#[test]
fn pure_mixed_phase() {
    let wave = |k: f64, p: f64| {
        (0..64)
            .map(|i| C((TAU * k * i as f64 / 64. + p).cos(), 0.))
            .collect::<Vec<_>>()
    };
    let a = wave(3., 0.);
    let b = wave(5., PI / 2.);
    let fa = fft(&a);
    let shifted = fft(&wave(3., 0.9));
    near(fa[3], C(32., 0.));
    assert!((fa[3] - shifted[3]).abs() > 1.);
    for i in 0..64 {
        assert!((fa[i].abs() - shifted[i].abs()).abs() < 1e-10)
    }
    let f = fft(&a.iter().zip(&b).map(|(&x, &y)| x + y).collect::<Vec<_>>());
    near(f[5], C(0., 32.));
    near(f[3], C(32., 0.));
    near(f[8], C::default());
}
#[test]
fn failure_integrity() {
    assert!(Transform::new(0).is_err());
    assert!(Transform::new(usize::MAX).is_err());
    let mut t = Transform::new(2048).unwrap();
    let mut b = Meter::default();
    let x = [C(1., 2.); 4];
    let good = t.apply(&x, Method::Fft, false, &mut b).unwrap().to_vec();
    for bad in [&[][..], &x[..3], &[C(f64::NAN, 0.)], &[C(f64::MAX, 0.); 2]] {
        assert!(t.apply(bad, Method::Fft, false, &mut b).is_err());
        assert_eq!(t.last(), good)
    }
    assert!(
        t.apply(&[C::default(); 1025], Method::Dft, false, &mut b)
            .is_err()
    );
    assert!(
        t.apply(
            &x,
            Method::Fft,
            false,
            &mut Meter::new(1, Duration::from_secs(1))
        )
        .is_err()
    );
    b.cancel();
    assert!(t.apply(&x, Method::Dft, false, &mut b).is_err());
    assert_eq!(t.last(), good);
}
#[test]
fn registered_parents() {
    let (mut l, e) = lab();
    let m = Metadata::pattern();
    let a = l
        .insert(Dataset(1, 1), e, m, &[1., 2., 3., 4.], "a")
        .unwrap();
    let b = l
        .insert(Dataset(2, 3), e, m, &[2., 0., 0., 0.], "b")
        .unwrap();
    for (i, (op, expected)) in [
        (Operation::Add, [3., 2., 3., 4.]),
        (Operation::Subtract, [-1., 2., 3., 4.]),
        (Operation::Weighted(0.5, -1.), [-1.5, 1., 1.5, 2.]),
        (Operation::ShiftAdd(1), [1., 4., 3., 4.]),
        (Operation::Multiply, [2., 0., 0., 0.]),
        (Operation::Correlation, [2., 8., 6., 4.]),
        (Operation::Convolution, [2., 4., 6., 8.]),
    ]
    .into_iter()
    .enumerate()
    {
        let k = Dataset(10 + i as u64, 1);
        let h = l.interact(i as u64, k, a, b, op).unwrap();
        let signal = l.get(h).unwrap();
        assert_eq!(signal.representation().parent, k);
        let record = signal.evidence().unwrap();
        assert_eq!(record.operation.definition().key, op.definition().key);
        assert_eq!(record.environment, l.canonical(e).unwrap());
        assert_eq!(record.parents, [Dataset(1, 1), Dataset(2, 3)]);
        assert_eq!(record.output, k);
        assert!(record.work > 0);
        for (x, y) in signal.samples().iter().zip(expected) {
            assert!((x - y).abs() < 1e-10)
        }
    }
    assert_eq!(l.get(a).unwrap().samples(), &[1., 2., 3., 4.]);
    assert!(l.insert(Dataset(1, 1), e, m, &[0.], "change").is_err());
    let mut other = Registry::new().unwrap();
    let id = other.intern(env()).unwrap();
    assert!(other.spectral_rule(e, Key(1, 1)).is_err());
    assert!(other.spectral_rule(id, Key(1, 2)).is_err());
    assert!(l.insert(Dataset(99, 1), id, m, &[1.], "foreign").is_err());
}
#[test]
fn domains_and_rollback() {
    let (mut l, e) = lab();
    let m = Metadata {
        kind: Kind::Measurement,
        dimension: [0, 1, 0],
        ..Metadata::pattern()
    };
    let a = l.insert(Dataset(1, 1), e, m, &[1., 2.], "a").unwrap();
    for (i, meta) in [
        Metadata { rate: None, ..m },
        Metadata {
            rate: Some(1.),
            ..m
        },
        Metadata {
            dimension: [1, 0, 0],
            ..m
        },
        Metadata { origin: 1, ..m },
        Metadata::pattern(),
    ]
    .into_iter()
    .enumerate()
    {
        let b = l
            .insert(Dataset(2 + i as u64, 1), e, meta, &[1., 2.], "b")
            .unwrap();
        let count = l.count();
        assert!(l.interact(3, Dataset(20, 1), a, b, Operation::Add).is_err());
        assert_eq!(l.count(), count)
    }
    let b = l.insert(Dataset(7, 1), e, m, &[1., 2.], "b").unwrap();
    let h = l
        .interact(3, Dataset(20, 1), a, b, Operation::Multiply)
        .unwrap();
    assert_eq!(l.get(h).unwrap().metadata().dimension, [0, 2, 0]);
    let count = l.count();
    assert!(
        l.interact(4, Dataset(21, 1), a, b, Operation::Weighted(f64::MAX, 1.))
            .is_err()
    );
    l.cancel();
    assert!(l.interact(4, Dataset(21, 1), a, b, Operation::Add).is_err());
    assert_eq!(l.count(), count);
}
#[test]
fn indexing_and_bounds() {
    let (mut l, e) = lab();
    let mut h = vec![];
    for i in 0..ACTIVE {
        let mut x = [0.; 32];
        x[i % 32] = 1.;
        h.push(
            l.insert(Dataset(i as u64, 1), e, Metadata::pattern(), &x, "pulse")
                .unwrap(),
        )
    }
    assert!(
        l.insert(Dataset(90, 1), e, Metadata::pattern(), &[1.], "extra")
            .is_err()
    );
    for method in [
        Metric::Euclidean,
        Metric::Full,
        Metric::Reduced,
        Metric::Rerank,
        Metric::Cosine,
    ] {
        assert_eq!(
            l.search(h[32], &h[..4], method).unwrap()[0].key,
            Dataset(0, 1)
        )
    }
    assert!(l.search(h[0], &h[..1], Metric::Full).is_err());
    assert!(l.search(h[0], &[h[1], h[1]], Metric::Full).is_err())
}
#[test]
fn partial_budget_and_environment() {
    let mut l = Lab::new(8, Meter::new(115, Duration::from_secs(30))).unwrap();
    let e = l.intern(env()).unwrap();
    let h = l
        .insert(Dataset(1, 1), e, Metadata::pattern(), &[1.; 8], "first")
        .unwrap();
    let b = l
        .insert(Dataset(1, 2), e, Metadata::pattern(), &[2.; 8], "second")
        .unwrap();
    let previous = l.costs().work;
    assert_eq!(
        l.interact(4, Dataset(3, 1), h, b, Operation::Add),
        Err("budget: spectral work")
    );
    assert!(l.costs().work > previous);
    assert_eq!(l.count(), 2);
    assert_eq!(l.get(h).unwrap().samples(), &[1.; 8]);
    let (mut second, f) = lab();
    let local = second
        .insert(Dataset(1, 1), f, Metadata::pattern(), &[3.; 8], "third")
        .unwrap();
    assert!(second.get(h).is_err());
    assert!(
        second
            .interact(1, Dataset(5, 1), local, b, Operation::Add)
            .is_err()
    );
    let mut diff = env();
    diff.numerical.tolerance = 1e-8;
    let other = second.intern(diff).unwrap();
    let x = second
        .insert(Dataset(2, 1), other, Metadata::pattern(), &[1.; 8], "other")
        .unwrap();
    assert_eq!(
        second.interact(1, Dataset(5, 1), local, x, Operation::Add),
        Err("environment mismatch")
    );
}
#[test]
fn nonlinear_and_cancellation() {
    let (mut l, e) = lab();
    let wave = |f: f64| {
        (0..64)
            .map(|i| (TAU * f * i as f64 / 64.).cos())
            .collect::<Vec<_>>()
    };
    let a = l
        .insert(Dataset(1, 1), e, Metadata::pattern(), &wave(3.), "cos3")
        .unwrap();
    let b = l
        .insert(Dataset(2, 1), e, Metadata::pattern(), &wave(5.), "cos5")
        .unwrap();
    let c = l
        .interact(1, Dataset(3, 1), a, b, Operation::Multiply)
        .unwrap();
    let z = l.get(c).unwrap().spectrum();
    near(z[2], C(16., 0.));
    near(z[8], C(16., 0.));
    near(z[3], C::default());
    assert!(l.interact(1, Dataset(4, 1), a, b, Operation::Add).is_err());
    let c = l.interact(2, Dataset(4, 1), a, b, Operation::Add).unwrap();
    near(l.get(c).unwrap().spectrum()[8], C::default());
}
