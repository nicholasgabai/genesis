use super::*;
fn batch(n: usize) -> Batch<'static> {
    let mut b = Batch::new().unwrap();
    for i in 0..n {
        b.add(Kind::Query, i as u64, None).unwrap();
    }
    b
}
#[test]
fn stops() {
    for reason in [
        Point::Dispatch,
        Point::Compute,
        Point::Validate,
        Point::Publish,
        Point::Panic,
    ] {
        let mut b = batch(4);
        b.fault = Some((1, reason));
        let r = b.run(1).unwrap();
        assert!(r.reconciled() && r.fault.is_some());
        assert_eq!(r.committed.len(), 1);
    }
    let b = batch(1);
    b.cancel();
    assert_eq!(b.run(1).unwrap().consumed, 0);
    let mut b = batch(1);
    b.start -= WALL;
    assert_eq!(b.run(1).unwrap().fault, Some("deadline"));
    for p in [2, 4].into_iter().filter(|&p| p <= capacity()) {
        let mut b = batch(8);
        b.fault = Some((p + 1, Point::Panic));
        let r = b.run(p).unwrap();
        assert!(r.reconciled() && r.failed > 0);
        assert_eq!(r.committed.len(), p + 1);
    }
}
#[test]
fn limits() {
    let mut b = batch(8);
    assert!(b.add(Kind::Query, 0, None).is_err());
    assert!(b.run(5).is_err());
    let mut b = batch(1);
    b.limit = 511;
    assert!(b.run(1).is_err());
    let mut b = batch(1);
    b.memory = 1;
    assert!(b.run(1).is_err());
    let mut b = batch(1);
    assert!(b.add(Kind::Many, 2, Some(Id(b.owner, 1))).is_err());
    assert!(b.add(Kind::Many, 2, Some(batch(1).jobs[0].id)).is_err());
    b.add(Kind::Many, 2, Some(b.jobs[0].id)).unwrap();
    let mut r = b.run(1).unwrap();
    assert!(r.reconciled());
    r.committed.push(r.committed[0]);
    assert!(!r.reconciled());
    r.committed.pop();
    r.returned += 1;
    assert!(!r.reconciled());
}
#[test]
fn same_bits() {
    let a = batch(8).run(1).unwrap();
    for p in [1, 2, 4].into_iter().filter(|&p| p <= capacity()) {
        let b = batch(8).run(p).unwrap();
        assert_eq!(a.committed, b.committed);
        assert_ne!(a.namespace, b.namespace);
        let mut x = batch(1);
        x.add(Kind::Check("G6v9"), 3, None).unwrap();
        let r = x.run(p).unwrap();
        assert!(r.reconciled() && r.fault.is_some());
        assert_eq!(r.committed.len(), 1)
    }
}
#[test]
fn invalid_verification_dependencies() {
    let valid = family::trial(42, "energy", "merge").unwrap().record;
    // A valid occurrence may contain either cost as a substring.
    let collision = valid.replacen(
        valid.split_whitespace().nth(1).unwrap(),
        "00000000000000000000000005124109",
        1,
    );
    for original in [valid, collision] {
        family::verify_family(&original).unwrap();
        reject_changed_dependencies(&original);
    }
}

fn reject_changed_dependencies(valid: &str) {
    let env = Environment::classical(crate::kernel::Units::Normalized);
    let mut changed = env;
    changed.numerical.tolerance *= 2.;
    let mutations = [
        ("G6v1", "G6v2"),
        ("eq1", "eq2"),
        ("add1", "add9"),
        ("6v1.", "6v2."),
        ("1+2", "2+1"),
        ("D 3", "D 4"),
        ("strong6:unsupported", "-"),
        ("impulses2", "impulses9"),
        ("reuse", "index"),
        (" 4109 ", " 4108 "),
        ("energy", "density"),
        ("eq1.add1.sm1", ""),
        (" 512 ", " 511 "),
    ];
    let mut bad: Vec<_> = mutations
        .iter()
        .map(|(a, b)| valid.replacen(a, b, 1))
        .collect();
    bad.push(valid.replace(
        &env.encode().unwrap().hex(),
        &changed.encode().unwrap().hex(),
    ));
    for input in bad {
        assert_ne!(input, valid);
        assert_eq!(
            input.split_whitespace().nth(1),
            valid.split_whitespace().nth(1)
        );
        assert!(family::verify_family(&input).is_err());
        let mut b = Batch::new().unwrap();
        b.add(Kind::Check(&input), 42, None).unwrap();
        let r = b.run(1).unwrap();
        assert!(r.committed.is_empty() && r.fault.is_some() && r.reconciled())
    }
}

#[test]
fn bounded_authority() {
    assert!(matches!(capacity(), 1 | 2));
    for n in [0, 3, 4, usize::MAX] {
        assert!(batch(1).run(n).is_err());
    }
}
