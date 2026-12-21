use genesis::{
    kernel::{Units::Normalized, WALL},
    knowledge::*,
    math::V,
};
#[test]
fn edge_energy() {
    let mut reg = Registry::new().unwrap();
    let id = reg.intern(Environment::classical(Normalized)).unwrap();
    for (field, m, x, want) in [
        (Field::Momentum, f64::MAX, 1e154, 5e307 / f64::MAX),
        (Field::Velocity, f64::MAX, 1.25, f64::MAX * 0.78125),
    ] {
        let mut s = State::new(0, Normalized);
        s.put(Field::Mass, Value::Scalar(m)).unwrap();
        s.put(field, Value::Vector(V(x, -0., 0.))).unwrap();
        let mut b = Budget::new(10000, WALL);
        let q = reg
            .search(&s, id, Field::Energy, Search::Backward, &mut b)
            .unwrap();
        assert!(
            q.plans[0]
                .run(&reg, id, &s, &mut b)
                .unwrap()
                .distance(Value::Scalar(want))
                .unwrap()
                <= 1e-12 * want
        );
    }
}
#[test]
fn extremes() {
    let mut r = Registry::new().unwrap();
    let id = r.intern(Environment::classical(Normalized)).unwrap();
    for (m, x) in [(f64::MAX, 2.), (f64::from_bits(1), 0.25)] {
        let mut s = State::new(0, Normalized);
        s.put(Field::Mass, Value::Scalar(m)).unwrap();
        s.put(Field::Velocity, Value::Vector(V(x, 0., 0.))).unwrap();
        assert!(r.execute(Key(3, 1), &s, id).unwrap().is_err());
    }
    assert!(!Field::Mass.valid(Value::Scalar(-0.)));
    assert!(!Field::Speed.valid(Value::Scalar(f64::NAN)));
    assert_eq!(V(1e308, 1., -1e308) + V(-1e308, 1., 1e308), V(0., 2., 0.));
}
