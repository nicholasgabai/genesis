use genesis::{
    kernel::{Units, WALL},
    knowledge::{Decision::*, Field::*, Value::*, *},
    math::V,
    matter::Object,
};
const U: Units = Units::Normalized;
fn env() -> Environment {
    Environment::classical(U)
}
fn budget() -> Budget {
    Budget::new(WORK_LIMIT, WALL)
}
fn state(pairs: &[(Field, Value)]) -> State {
    let mut s = State::new(7, U);
    for &(f, v) in pairs {
        s.put(f, v).unwrap()
    }
    s
}
fn base() -> State {
    state(&[
        (Mass, Scalar(2.)),
        (Radius, Scalar(3.)),
        (Velocity, Vector(V(3., 4., 0.))),
        (Acceleration, Vector(V(0., -5., 1.))),
        (WaveSpeed, Scalar(330.)),
        (Frequency, Scalar(110.)),
    ])
}
fn rule(i: u16) -> &'static Equation {
    equation(Key(i, 1)).unwrap()
}
fn close(a: Value, b: Value) {
    assert!(
        a.distance(b).unwrap() <= 1e-12 * b.magnitude().max(1.),
        "{a:?} {b:?}"
    )
}
#[test]
fn canonical() {
    let mut r = Registry::new().unwrap();
    let a = r.intern(env()).unwrap();
    assert_eq!(a, r.intern(env()).unwrap());
    let mut other = env();
    other.physical.gravity = Some(5.);
    let b = r.intern(other).unwrap();
    assert_ne!(a, b);
    assert!(std::ptr::eq(rule(10), &RULES[9]));
    // Revision 2 is now unconstructable here. The private stale_and_unknown test checks it.
    assert!(Registry::new().unwrap().environment(a).is_err());
    assert!(equation(Key(1, 2)).is_err());
    assert!(equation(Key(0, 1)).is_err());
    assert!(check_catalog(&[Key(1, 1); 2]).is_err());
    assert!(check_catalog(&[Key(1, 1); 12]).is_err());
    for (i, f) in FIELDS.into_iter().enumerate() {
        assert_eq!(i, f as usize)
    }
    for (i, eq) in RULES.iter().enumerate() {
        assert_eq!(eq.key, Key(i as u16 + 1, 1));
        assert!(!eq.source.is_empty());
    }
}
#[test]
fn type_safety() {
    let mut s = State::new(9, U);
    for (obj, u, d) in [
        (8, U, Mass.dimension()),
        (9, Units::Si, Mass.dimension()),
        (9, U, Volume.dimension()),
        (9, U, Confidence.dimension()),
    ] {
        assert!(s.bind(obj, u, Mass, d, Scalar(1.)).is_err())
    }
    for f in [Mass, Frequency, WaveSpeed, Radius, Volume] {
        for v in [0., -1., f64::NAN, f64::INFINITY] {
            assert!(s.put(f, Scalar(v)).is_err())
        }
    }
    assert!(s.put(Speed, Vector(V::default())).is_err());
    assert!(s.put(Velocity, Scalar(1.)).is_err());
    assert!(s.put(Confidence, Scalar(1.1)).is_err());
    assert_eq!(s.mask(), 0);
    s.put(Confidence, Scalar(0.5)).unwrap();
    assert!(s.put(Confidence, Scalar(1.)).is_err());
    assert_eq!(rule(3).applicability(&s, &env()), Insufficient);
    assert_eq!(Velocity.dimension(), Speed.dimension());
    assert_ne!(Speed, WaveSpeed);
    assert_eq!(Energy.dimension(), Dimension::Physical([1, 2, -2]));
}
#[test]
fn independent_catalog() {
    let mut s = base();
    let answers = [
        Scalar(113.09733552923255),
        Scalar(0.01768388256576615),
        Vector(V(6., 8., 0.)),
        Vector(V(3., 4., 0.)),
        Scalar(5.),
        Scalar(25.),
        Scalar(25.),
        Vector(V(0., -10., 2.)),
        Vector(V(0., -5., 1.)),
        Scalar(2. / 9.),
        Scalar(3.),
    ];
    for (r, expected) in RULES.iter().zip(answers) {
        let v = r.evaluate(&s, &env()).unwrap();
        close(v, expected);
        if s.get(r.output).is_none() {
            s.put(r.output, v).unwrap()
        }
    }
}
#[test]
fn g0_agreement() {
    let mut s = base();
    let o = Object {
        units: U,
        id: 7,
        m: 2.,
        radius: 3.,
        v: V(3., 4., 0.),
        x: V::default(),
        mix: 0,
        flags: 0,
        birth: 0.,
    };
    s.put(Volume, Scalar(o.volume().unwrap())).unwrap();
    for (i, y) in [
        (1, Scalar(o.volume().unwrap())),
        (2, Scalar(o.density().unwrap())),
        (3, Vector(o.momentum().unwrap())),
        (6, Scalar(o.kinetic().unwrap())),
        (10, Scalar(o.surface_g().unwrap())),
    ] {
        close(rule(i).evaluate(&s, &env()).unwrap(), y)
    }
}
#[test]
fn metamorphic() {
    let make = |m, v, r| {
        state(&[
            (Mass, Scalar(m)),
            (Velocity, Vector(v)),
            (Radius, Scalar(r)),
        ])
    };
    let f = |i, s: &State| rule(i).evaluate(s, &env()).unwrap();
    let v = V(3., 4., 0.);
    let double = make(4., v, 6.);
    close(f(3, &double), Vector(V(12., 16., 0.)));
    close(f(6, &make(2., v * 2., 3.)), Scalar(100.));
    close(f(1, &double), Scalar(8. * f(1, &base()).magnitude()));
    let mut e = env();
    e.physical.gravity = Some(3.);
    close(
        rule(10).evaluate(&base(), &e).unwrap(),
        Scalar(3. * f(10, &base()).magnitude()),
    );
    close(f(3, &make(2., V(-4., 3., 0.), 3.)), Vector(V(-8., 6., 0.)));
}
#[test]
fn convert_physical_result() {
    let mut si = State::new(7, Units::Si);
    for f in [Mass, Radius, Velocity] {
        si.put(f, f.convert(base().get(f).unwrap(), U, Units::Si).unwrap())
            .unwrap()
    }
    for i in [3, 6, 10] {
        let r = rule(i);
        let a = r.evaluate(&si, &Environment::classical(Units::Si)).unwrap();
        let b = r
            .output
            .convert(r.evaluate(&base(), &env()).unwrap(), U, Units::Si)
            .unwrap();
        assert!((a.magnitude() / b.magnitude() - 1.).abs() < 1e-12);
        close(a, b)
    }
    assert_eq!(rule(10).evaluate(&si, &env()), Err(Invalid));
    assert!(Confidence.convert(Scalar(1.), U, Units::Si).is_err())
}
#[test]
fn applicability_and_cache() {
    let mut r = Registry::new().unwrap();
    let mut b = budget();
    let mut contexts = [env(); 9];
    contexts[1].physical.sphere = None;
    contexts[2].physical.model = Some(Model::StrongField);
    contexts[3].physical.sphere = Some(false);
    contexts[4].physical.gravity = None;
    contexts[5].physical.low_speed = Some(false);
    contexts[6].physical.inertial = Some(false);
    contexts[7].physical.phase_wave = None;
    contexts[8].physical.model = None;
    for (e, (id, expected)) in contexts.into_iter().zip([
        (1, Applicable),
        (1, Insufficient),
        (10, Unsupported),
        (1, Inapplicable),
        (10, Insufficient),
        (6, Unsupported),
        (3, Inapplicable),
        (11, Insufficient),
        (8, Insufficient),
    ]) {
        let k = r.intern(e).unwrap();
        assert_eq!(rule(id).applicability(&base(), &e), expected);
        let scan = r.resolve(&base(), k, Mode::Scan, &mut b).unwrap();
        for mode in [Mode::Indexed, Mode::Cached, Mode::Cached] {
            assert_eq!(scan, r.resolve(&base(), k, mode, &mut b).unwrap())
        }
    }
    assert_eq!(r.cache().plan_hits, 9);
    assert_eq!(r.cache().candidate_hits, 17);
    let mut bad = env();
    bad.physical.gravity = Some(f64::NAN);
    assert!(r.intern(bad).is_err());
}
#[test]
fn exhaustive_masks() {
    let mut r = Registry::new().unwrap();
    let id = r.intern(env()).unwrap();
    for high in 0..16u16 {
        let mut b = budget();
        for low in 0..4096u16 {
            let mask = high << 12 | low;
            let mut s = State::new(2, U);
            for f in FIELDS {
                if f.bit() & mask != 0 {
                    s.put(
                        f,
                        if f.vector() {
                            Vector(V(1., 1., 1.))
                        } else {
                            Scalar(1.)
                        },
                    )
                    .unwrap()
                }
            }
            let scan = r.resolve(&s, id, Mode::Scan, &mut b).unwrap();
            for m in [Mode::Indexed, Mode::Cached] {
                assert_eq!(r.resolve(&s, id, m, &mut b).unwrap(), scan)
            }
        }
    }
}
#[test]
fn composition() {
    let mut r = Registry::new().unwrap();
    let e = r.intern(env()).unwrap();
    let mut b = budget();
    let short = r.compose(&base(), e, 1, &mut b).unwrap();
    assert!(short.truncated);
    assert!(short.state.get(Density).is_none());
    let chain = r.compose(&base(), e, 8, &mut b).unwrap();
    assert!(!chain.truncated);
    assert_eq!(chain.paths.len(), 11);
    assert!(
        chain
            .paths
            .iter()
            .any(|p| p.equation == Key(7, 1) && p.relation == Relation::Confirmed && p.depth == 2)
    );
    assert_eq!(chain, r.compose(&base(), e, 8, &mut b).unwrap());
    let mut conflict = base();
    conflict.put(Energy, Scalar(1.)).unwrap();
    let c = r.compose(&conflict, e, 8, &mut b).unwrap();
    assert_eq!(c.state.get(Energy), Some(Scalar(1.)));
    assert_eq!(
        c.paths
            .iter()
            .filter(|p| p.relation == Relation::Conflict)
            .count(),
        2
    );
}
#[test]
fn evidence() {
    let mut r = Registry::new().unwrap();
    let id = r.intern(env()).unwrap();
    let mut b = budget();
    let mut journal = Journal::new().unwrap();
    let s = r
        .verify(
            11,
            Key(6, 1),
            id,
            &base(),
            Reference::Analytic(Scalar(24.)),
            &mut b,
        )
        .unwrap();
    assert_eq!(s.verdict, Verdict::NumericalFail);
    assert_eq!(s.errors, Some((1., 1. / 24.)));
    let absent = r
        .verify(
            12,
            Key(6, 1),
            id,
            &state(&[]),
            Reference::Analytic(Scalar(25.)),
            &mut b,
        )
        .unwrap();
    assert_eq!(absent.verdict, Verdict::Rejected);
    assert_eq!(absent.decision, Insufficient);
    assert_eq!(absent.errors, None);
    for _ in 0..EVIDENCE_LIMIT {
        journal.record(&r, s.clone()).unwrap()
    }
    assert!(journal.record(&r, absent).is_err());
    assert_eq!(journal.entries()[0], s)
}
#[test]
fn exhaustion() {
    let mut r = Registry::new().unwrap();
    let id = r.intern(env()).unwrap();
    let s = base();
    let mut b = Budget::new(30, WALL);
    assert!(r.compose(&s, id, 8, &mut b).is_err());
    assert_eq!(s, base());
    assert!(b.remaining() < 30);
    let mut b = budget();
    assert!(r.compose(&s, id, 9, &mut b).is_err());
    b.cancel();
    assert!(r.compose(&s, id, 2, &mut b).is_err());
    for i in 2..=ENV_LIMIT {
        let mut e = env();
        e.physical.gravity = Some(i as f64);
        r.intern(e).unwrap();
    }
    let mut e = env();
    e.physical.gravity = None;
    assert!(r.intern(e).is_err());
    assert_eq!(r.intern(env()).unwrap(), id);
}
#[test]
fn extremes() {
    let a = state(&[(Mass, Scalar(1e200)), (Volume, Scalar(1e100))]);
    close(rule(2).evaluate(&a, &env()).unwrap(), Scalar(1e100));
    assert_eq!(
        rule(1).evaluate(&state(&[(Radius, Scalar(1e200))]), &env()),
        Err(Invalid)
    );
    close(
        rule(6)
            .evaluate(
                &state(&[(Velocity, Vector(V::default())), (Mass, Scalar(1.))]),
                &env(),
            )
            .unwrap(),
        Scalar(0.),
    )
}
#[test]
fn tolerance_is_context() {
    let mut r = Registry::new().unwrap();
    let a = r.intern(env()).unwrap();
    let mut strict = env();
    strict.numerical.tolerance = 1e-15;
    let b = r.intern(strict).unwrap();
    assert_ne!(a, b);
    let eval = |e| {
        r.verify(
            1,
            Key(6, 1),
            e,
            &base(),
            Reference::Analytic(Scalar(25. + 1e-12)),
            &mut budget(),
        )
        .unwrap()
    };
    assert_eq!(eval(a).verdict, Verdict::NumericalPass);
    assert_eq!(eval(b).verdict, Verdict::NumericalFail);
    assert_eq!(eval(a).observed, eval(b).observed);
}
#[test]
fn cached_plans_do_not_reuse_values() {
    let mut r = Registry::new().unwrap();
    let id = r.intern(env()).unwrap();
    let mut b = budget();
    for (speed, energy) in [
        (3., Ok(Scalar(9.))),
        (4., Ok(Scalar(16.))),
        (1e-200, Err(Invalid)),
        (f64::MAX, Err(Invalid)),
    ] {
        let s = state(&[(Mass, Scalar(2.)), (Velocity, Vector(V(speed, 0., 0.)))]);
        let matched = r.resolve(&s, id, Mode::Cached, &mut b).unwrap();
        let r6 = matched.iter().find(|r| r.key == Key(6, 1)).unwrap();
        assert_eq!(r6.evaluate(&s, &env()), energy)
    }
    assert_eq!(r.cache().plan_hits, 3);
}
