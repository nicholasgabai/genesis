use super::*;
fn tree() -> Tree {
    Tree::new(Registry::new().unwrap().intern(base()).unwrap())
}
#[test]
fn ancestry() {
    let mut t = tree();
    let a = t.insert(&[]).unwrap();
    let b = t.insert(&[a]).unwrap();
    for wrong in [
        Ticket { index: 2, ..b },
        Ticket { revision: 2, ..b },
        tree().insert(&[]).unwrap(),
    ] {
        assert!(t.insert(&[wrong]).is_err())
    }
    assert!(t.insert(&[b, b]).is_err());
    let c = t.insert(&[a]).unwrap();
    assert!(t.insert(&[a]).is_err());
    let d = t.insert(&[c, b]).unwrap();
    assert!(t.insert(&[d]).is_err());
    t.insert(&[c, b]).unwrap();
    assert!(t.insert(&[b]).is_err());
    assert_eq!(t.len, 5)
}
#[test]
fn merger_failures() {
    let mut t = tree();
    let a = t.insert(&[]).unwrap();
    let mut b = Budget::new(10000, WALL);
    let sources = std::array::from_fn(|i| train(i, t.insert(&[a]).unwrap(), &mut b).unwrap());
    let first = sources[0];
    for invalid in [
        Source {
            version: 2,
            ..first
        },
        Source {
            origin: sources[1].origin,
            ..first
        },
        Source {
            observation: Value::Scalar(999.),
            ..first
        },
        Source {
            plan: sources[1].plan,
            ..first
        },
        Source {
            context: problem("changed", 0).unwrap().env.encode().unwrap(),
            ..first
        },
    ] {
        assert!(reconcile(&t, [invalid, sources[1]], &mut b, false).is_err())
    }
    let mut cancel = Budget::new(10000, WALL);
    assert!(reconcile(&t, sources, &mut cancel, true).is_err());
    let bundle = reconcile(&t, sources, &mut b, false).unwrap();
    assert!(restore_training(0, &[Key(6, 2)], first.context).is_err());
    assert!(restore_training(1, &[Key(2, 1), Key(1, 1)], first.context).is_err());
    assert!(restore_training(0, &[], first.context).is_err());
    assert_eq!(bundle.negative, Decision::Unsupported);
    assert_eq!(bundle.plans[0], Some(first.plan));
}
#[test]
fn charges() {
    let mut l = Ledger {
        used: 0,
        held: 0,
        start: Instant::now(),
    };
    l.begin(100).unwrap();
    assert!(l.begin(1).is_err());
    assert!(l.end(101).is_err());
    assert_eq!(l.end(60), Ok(40));
    assert!(l.end(0).is_err());
    let good = l
        .job(1000, |b| {
            solve(problem("energy", 33)?, "cold", [None; 2], 0, b)
        })
        .unwrap();
    let before = l.used;
    assert!(
        l.job(100, |b| {
            b.charge(5)?;
            b.cancel();
            b.charge(1)
        })
        .is_err()
    );
    assert_eq!(l.used, before + 5);
    assert!(
        l.job(2, |b| {
            b.charge(1)?;
            b.charge(2)
        })
        .is_err()
    );
    assert_eq!(l.used, before + 6);
    assert_eq!(l.held, 0);
    assert!(l.begin(TOTAL).is_err());
    assert!(good.value.is_some());
    l.start -= WALL;
    assert!(l.begin(1).is_err());
}
#[test]
fn streams_and_control() {
    let mut rng = Streams::new(42, "family");
    rng.draw(3);
    rng.draw(4);
    assert_eq!(branch(42, 1).unwrap(), rng.draw(5));
    assert_ne!(branch(42, 0), branch(42, 1));
    for p in ["index", "ordinary", "quota"] {
        ablate(42, p).unwrap();
    }
    let a = trial(42, "energy", "merge").unwrap().record;
    let b = trial(42, "energy", "merge").unwrap().record;
    assert_ne!(a, b);
    assert_eq!(
        a.lines().skip(1).collect::<Vec<_>>(),
        b.lines().skip(1).collect::<Vec<_>>()
    );
}
#[test]
fn systematic() {
    let mut count = 0;
    for case in CASES {
        let data = trial(42, case, "merge").unwrap().record;
        let rows: Vec<_> = data.lines().collect();
        for (i, row) in rows.iter().enumerate() {
            let fields: Vec<_> = row.split(' ').collect();
            for k in 0..fields.len() {
                for action in 0..3 {
                    let mut f = fields.clone();
                    match action {
                        0 => {
                            f.remove(k);
                        }
                        1 => f.insert(k, f[k]),
                        _ => f[k] = "!",
                    }
                    let bad = data.replacen(row, &f.join(" "), 1);
                    assert!(audit::independent(&bad).is_err());
                    count += 1;
                }
            }
            for replacement in [
                String::new(),
                format!("{row}\n{row}\n"),
                format!("{}\n", rows[(i + 1) % 4]),
            ] {
                assert!(
                    audit::independent(&data.replacen(&format!("{row}\n"), &replacement, 1))
                        .is_err()
                );
                count += 1;
            }
        }
        for (a, b) in [
            ("1+2", "2+1"),
            ("D 4", "D 3"),
            ("eq1.add1.sm1", "eq1.add2.sm1"),
            ("impulses2", "impulses3"),
            ("strong6:unsupported", "-"),
        ] {
            assert!(audit::independent(&data.replace(a, b)).is_err());
            count += 1;
        }
        assert!(audit::independent(&data[..data.len() - 1]).is_err());
        count += 1;
    }
    println!("{count} independent mutation failures as expected");
}
#[test]
fn incorrect_role() {
    let mut b = Budget::new(10000, WALL);
    let density = restore_training(1, PATHS[1], base().encode().unwrap()).unwrap();
    assert!(
        solve(
            problem("energy", 0).unwrap(),
            "merge",
            [Some(density), None],
            0,
            &mut b
        )
        .is_err()
    );
}
#[test]
fn selective() {
    let t = trial(42, "strong", "merge").unwrap();
    let view = project(
        &t.record,
        Select {
            plans: [true, false],
            negatives: true,
            counterexamples: true,
            ..Select::default()
        },
    )
    .unwrap();
    assert!(view.negative.is_some() && view.plans[0].is_some() && view.counterexample.is_some());
    assert!(
        view.hypothesis.is_none()
            && view.physical_root.is_none()
            && view.plans[1].is_none()
            && view.inventory.is_none()
    );
    let u = trial(42, "strong", "merge").unwrap();
    assert_ne!(
        view.namespace,
        project(&u.record, Select::default()).unwrap().namespace
    );
    let plan = view.plans[0].unwrap();
    drop(t);
    let result = solve(
        problem("energy", 88).unwrap(),
        "child",
        [Some(plan), None],
        88,
        &mut Budget::new(1000, WALL),
    )
    .unwrap();
    assert_eq!(result.strategy, "reuse");
}
