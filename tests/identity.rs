use genesis::{
    kernel::{Units, WALL},
    knowledge::*,
};
fn env() -> Environment {
    Environment::classical(Units::Normalized)
}
fn budget() -> Budget {
    Budget::new(WORK_LIMIT, WALL)
}
fn state() -> State {
    let mut s = State::new(7, Units::Normalized);
    s.put(Field::Mass, Value::Scalar(2.)).unwrap();
    s.put(Field::Radius, Value::Scalar(3.)).unwrap();
    s
}
const KEY: Key = Key(10, 1);
#[test]
fn substitution_and_cache() {
    let mut a = Registry::new().unwrap();
    let mut b = Registry::new().unwrap();
    let mut strong = env();
    strong.physical.model = Some(Model::StrongField);
    let foreign = a.intern(strong).unwrap();
    let local = b.intern(env()).unwrap();
    assert_eq!(a.local_row(foreign).unwrap(), b.local_row(local).unwrap());
    assert_ne!(foreign, local);
    let s = state();
    assert_eq!(a.execute(KEY, &s, foreign), Ok(Err(Decision::Unsupported)));
    assert!(b.execute(KEY, &s, local).unwrap().is_ok());
    let mut work = budget();
    for _ in 0..2 {
        b.resolve(&s, local, Mode::Cached, &mut work).unwrap();
    }
    let left = work.remaining();
    for mode in [Mode::Cached, Mode::Scan, Mode::Indexed] {
        assert_eq!(
            b.resolve(&s, foreign, mode, &mut work),
            Err("identity: foreign registry")
        )
    }
    assert_eq!(b.cache().queries, 2);
    assert_eq!(b.cache().plan_hits, 1);
    assert!(b.environment(foreign).is_err());
    assert!(b.local_row(foreign).is_err());
    assert!(b.applicability(KEY, &s, foreign).is_err());
    assert!(b.execute(KEY, &s, foreign).is_err());
    assert!(b.export(foreign).is_err());
    assert!(b.compose(&s, foreign, 8, &mut work).is_err());
    assert!(
        b.verify(
            1,
            KEY,
            foreign,
            &s,
            Reference::Policy(Decision::Unsupported),
            &mut work
        )
        .is_err()
    );
    assert_eq!(left, work.remaining());
    assert_eq!(s, state());
    let sig = a
        .verify(
            1,
            KEY,
            foreign,
            &s,
            Reference::Policy(Decision::Unsupported),
            &mut work,
        )
        .unwrap();
    let mut j = Journal::new().unwrap();
    assert!(j.record(&b, sig.clone()).is_err());
    assert!(j.entries().is_empty());
    j.record(&a, sig).unwrap();
    let other = b
        .verify(
            2,
            KEY,
            local,
            &s,
            Reference::Policy(Decision::Applicable),
            &mut work,
        )
        .unwrap();
    assert!(j.record(&b, other).is_err());
    assert_eq!(j.entries().len(), 1)
}
#[test]
fn lifetime_and_transfer() {
    let mut a = Registry::new().unwrap();
    let original = a.intern(env()).unwrap();
    let content = a.export(original).unwrap();
    drop(a);
    let mut b = Registry::new().unwrap();
    let id = b.import(content, content.bytes()).unwrap();
    assert_ne!(id, original);
    assert!(b.environment(original).is_err());
    assert_eq!(id, b.intern(env()).unwrap());
    let mut changed = env();
    changed.physical.gravity = None;
    let new = changed.encode().unwrap();
    assert!(b.import(content, new.bytes()).is_err());
    assert_eq!(b.environments().count(), 1);
    assert_ne!(id, b.import(new, new.bytes()).unwrap());
    assert_eq!(b.export(id).unwrap(), content)
}
#[test]
fn encoding_and_collisions() {
    let mut contexts = [env(); 11];
    contexts[1] = Environment::classical(Units::Si);
    contexts[2].physical.gravity = None;
    contexts[3].physical.gravity = Some(1f64.next_up());
    contexts[4].physical.model = None;
    contexts[5].physical.low_speed = None;
    contexts[6].physical.sphere = None;
    contexts[7].physical.inertial = None;
    contexts[8].physical.phase_wave = None;
    contexts[9].numerical.tolerance = 1e-12f64.next_up();
    contexts[10].physical.sphere = Some(false);
    let mut r = Registry::new().unwrap();
    let mut keys = Vec::new();
    for e in contexts {
        let key = e.encode().unwrap();
        assert_eq!(key, Portable::parse(&key.hex()).unwrap());
        assert_eq!(key.decode().unwrap(), e);
        assert!(!keys.contains(&key));
        keys.push(key);
        // Every key enters the same bucket: no fingerprint used for discrimination.
        let id = r.import(key, key.bytes()).unwrap();
        assert_eq!(r.export(id).unwrap(), key);
    }
    assert_eq!(r.environments().count(), contexts.len());
    let mut si = env();
    si.physical.units = Units::Si;
    assert_ne!(si.encode().unwrap(), keys[0]);
    let hex = keys[0].hex();
    for i in [0, 2, 10, 18, 40] {
        let mut x = hex.clone();
        x.replace_range(i * 2..i * 2 + 2, "ff");
        assert!(Portable::parse(&x).is_err())
    }
    for s in ["", "01", "zz", &"z".repeat(98)] {
        assert!(Portable::parse(s).is_err())
    }
    for n in [-0., 0., f64::NAN, f64::INFINITY] {
        let mut e = env();
        e.physical.gravity = Some(n);
        assert!(e.encode().is_err());
        e = env();
        e.numerical.tolerance = n;
        assert!(e.encode().is_err())
    }
}
#[test]
fn occurrence_and_cancellation() {
    let mut r = Registry::new().unwrap();
    let e = r.intern(env()).unwrap();
    let mut j = Journal::new().unwrap();
    for i in [1, 2] {
        let sig = r
            .verify(
                i,
                KEY,
                e,
                &state(),
                Reference::Analytic(Value::Scalar(2. / 9.)),
                &mut budget(),
            )
            .unwrap();
        j.record(&r, sig).unwrap()
    }
    let rows = j.entries();
    assert_ne!(rows[0].experiment, rows[1].experiment);
    assert_eq!(rows[0].observed, rows[1].observed);
    let mut b = budget();
    b.cancel();
    assert!(
        r.verify(
            3,
            KEY,
            e,
            &state(),
            Reference::Policy(Decision::Applicable),
            &mut b
        )
        .is_err()
    );
    assert!(r.compose(&state(), e, 8, &mut b).is_err());
    assert_eq!(j.entries().len(), 2);
}
#[test]
fn transfer_preserves_source_and_forced_collision() {
    let mut a = Registry::new().unwrap();
    let mut b = Registry::new().unwrap();
    let mut strong = env();
    strong.physical.model = Some(Model::StrongField);
    let x = a.intern(env()).unwrap();
    let y = a.intern(strong).unwrap();
    let one = a.send_environment(x, 41).unwrap();
    let two = a.send_environment(y, 42).unwrap();
    let fingerprint = |_: Portable| 0u8;
    assert_eq!(fingerprint(one.identity), fingerprint(two.identity));
    let mut crossed = one;
    crossed.content = two.content;
    assert!(b.receive_environment(&crossed).is_err());
    assert_eq!(b.environments().count(), 0);
    let local = b.receive_environment(&one).unwrap();
    assert_ne!(local, x);
    assert_ne!(local, b.receive_environment(&two).unwrap());
    assert_eq!(local, b.receive_environment(&one).unwrap());
    assert_eq!(one.source_occurrence, 41);
    assert_eq!(two.source_occurrence, 42);
    assert!(b.send_environment(x, 43).is_err())
}
