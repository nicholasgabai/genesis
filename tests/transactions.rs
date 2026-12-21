use genesis::universe::*;
fn run(l: Limits) -> Report {
    let r = experiment(4101, "g4-base-detached", l).unwrap();
    invariants(&r.trace, &r.bundle).unwrap();
    verify(&r.trace, &r.bundle).unwrap();
    r
}
#[test]
fn limits_and_neighbors() {
    for base in [32, 48, 64, 80, 96, 112, 128, 144, 160, 176, 496] {
        for coefficients in base - 1..=base + 1 {
            let r = run(Limits {
                coefficients,
                ..Default::default()
            });
            assert_eq!(r.m.hits, usize::from(coefficients >= 48));
            if (80..112).contains(&coefficients) {
                assert_eq!(r.m.events, 2);
                assert_eq!(r.event, Event::Exhausted);
            }
            if (144..160).contains(&coefficients) {
                assert_eq!(r.event, Event::Exhausted);
                assert!(
                    r.trace
                        .lines()
                        .any(|l| l.starts_with("summary ") && !l.contains("second=0 "))
                );
            }
            if (48..80).contains(&coefficients) {
                assert_eq!(r.m.events, 1);
                assert_eq!(r.event, Event::Exhausted);
                assert!(
                    r.trace
                        .contains("Exhausted convergent published=1 useful=1")
                );
            }
        }
    }
}
#[test]
fn late_faults() {
    for stage in [
        "late-materialization",
        "late-computation",
        "late-reference",
        "late-publication",
        "harvest",
        "verification",
    ] {
        for cancel in [true, false] {
            let r = run(Limits {
                stop: Some(stage),
                deny: (!cancel).then_some(stage),
                ..Default::default()
            });
            assert_eq!(
                r.event,
                if cancel {
                    Event::Cancelled
                } else {
                    Event::Exhausted
                }
            );
            assert_eq!(r.m.hits, 1);
            assert_eq!(r.m.events, if stage.starts_with("late-") { 1 } else { 6 });
        }
    }
    for (deny, event) in [
        ("late-invalid", Event::Invalid),
        ("late-numerical", Event::Numerical),
    ] {
        let r = run(Limits {
            deny: Some(deny),
            stop: Some("late-publication"),
            ..Default::default()
        });
        assert_eq!(r.event, event);
        assert_eq!(r.m.events, 1);
        assert_eq!(r.m.hits, 1);
    }
}
#[test]
fn witness() {
    let r = run(Default::default());
    for (a, b) in [
        ("minimum=3", "minimum=99"),
        ("members=8191", "members=0"),
        ("decision 3 1 2", "decision 3 1 999"),
        ("quota=12288", "quota=1"),
        ("pair 2 0 1 0 derive", "pair 2 16 1 0 derive"),
        ("published=3", "published=4"),
        ("released_bytes=", "released_bytes=1"),
        ("operation=1v1", "operation=1v2"),
        ("unique=12", "unique=13"),
        ("operations=3", "operations=4"),
        ("unused=", "unused=1"),
        ("graph 1", "graph 3"),
        ("environment 01", "environment 02"),
    ] {
        let s = r.trace.replacen(a, b, 1);
        assert_ne!(s, r.trace);
        assert!(invariants(&s, &r.bundle).is_err(), "{a}");
    }
    let mut b = r.bundle.clone();
    for i in [5, 30, 120, b.len() - 20] {
        b[i] ^= 128;
        assert!(invariants(&r.trace, &b).is_err(), "{i}");
        b[i] ^= 128;
    }
}
#[test]
fn contradictory_dispositions() {
    let r = run(Limits {
        coefficients: 48,
        ..Default::default()
    });
    assert_eq!(r.m.failed, 95);
    for (a, b) in [
        ("hits=1 false=0 missed=0", "hits=0 false=0 missed=1"),
        ("attempt 3 work=95", "attempt 3 work=96"),
        ("failed Add", "failed Multiply"),
        ("retained=936", "retained=937"),
        ("dissolve 1", "dissolve 9"),
        ("published_work=382", "published_work=381"),
    ] {
        let s = r.trace.replace(a, b);
        assert_ne!(s, r.trace);
        assert!(invariants(&s, &r.bundle).is_err(), "{a}");
    }
    let s = r
        .trace
        .replace("return 3 Exhausted", "return 3 Completed")
        .replace("outcome 3 Exhausted", "outcome 3 EventLimit");
    assert!(invariants(&s, &r.bundle).is_err());
}
