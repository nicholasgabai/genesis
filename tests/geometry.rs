use genesis::{experiments::configured, kernel::*, math::V, matter::*};
const L: Law = Law {
    units: Units::Normalized,
    eps: 0.01,
    dt: 0.001,
};
fn run(theta: Option<f64>) -> Run {
    Run {
        steps: 1,
        samples: 2,
        theta,
    }
}
#[test]
fn full_open() {
    for (s, n) in [
        ("uniform", 0),
        ("uniform", 1),
        ("symmetric", 3),
        ("uniform", 255),
        ("clustered", 255),
        ("gaussian", 255),
    ] {
        let make = |t| configured(s, n, 42, run(t), L, WALL).unwrap();
        let a = make(None);
        let mut b = make(Some(0.));
        assert_eq!(b.meter().aggregate, 0);
        assert_eq!(b.meter().force, 2 * a.meter().force);
        for (x, y) in a.acceleration().iter().zip(b.acceleration()) {
            assert!((*x - *y).norm() < 1e-11)
        }
        let bytes = b.bytes();
        b.step().unwrap();
        assert_eq!(bytes, b.bytes());
        for i in 0..n {
            assert_eq!(a.state().get(i).unwrap().id, b.state().get(i).unwrap().id)
        }
    }
}
#[test]
fn coincident_and_extreme() {
    for angle in [0., 1.] {
        let mut t = Table::new().unwrap();
        let mix = t.intern(&[(1, 1.)]).unwrap();
        let mut s = Store::new(32, L.units, t).unwrap();
        for i in 0..32 {
            s.insert(Object {
                units: L.units,
                id: 100 - i,
                x: V(
                    match i {
                        0 => 1e100,
                        1 => -1e100,
                        _ => 0.,
                    },
                    0.,
                    0.,
                ),
                v: V::default(),
                m: 1.,
                radius: 1.,
                mix,
                birth: 0.,
                flags: 0,
            })
            .unwrap()
        }
        let u = Universe::configured(s, L, run(Some(angle)), Meter::new(WALL)).unwrap();
        assert!(u.acceleration()[0].0 < 0.);
        assert_eq!(u.acceleration()[2], V::default());
        if angle == 0. {
            assert_eq!(u.meter().force, 32 * 31);
            assert!((u.acceleration()[1].0 * 1e200 - 30.25).abs() < 1e-12);
        } else {
            assert_eq!((u.meter().force, u.meter().aggregate), (961, 1));
            let distance = 1. + 1. / 31.;
            assert!((u.acceleration()[1].0 * 1e200 - 31. / (distance * distance)).abs() < 1e-12);
        }
    }
}
#[test]
fn approximate_determinism() {
    let make = || configured("uniform", 500, 42, run(Some(0.8)), L, WALL).unwrap();
    let mut a = make();
    let mut b = make();
    assert!(a.meter().aggregate > 0);
    a.step().unwrap();
    b.step().unwrap();
    assert_eq!(a.acceleration(), b.acceleration());
    assert_eq!(a.stats().unwrap(), b.stats().unwrap());
}
#[test]
fn limits() {
    for t in [-1., 1.01, f64::NAN] {
        assert!(run(Some(t)).preflight(10).is_err())
    }
    assert!(run(Some(0.8)).preflight(10000).is_err());
    assert!(run(None).preflight(10000).is_err());
    assert_eq!(
        Run {
            steps: 0,
            samples: 0,
            theta: Some(0.8)
        }
        .preflight(10000),
        Ok(99990000)
    );
}
