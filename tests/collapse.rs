use genesis::universe::*;
#[test]
fn integrity() {
    let run = || experiment(42, "g4-base-collapse", Limits::default()).unwrap();
    let a = run();
    let b = run();
    assert!(a.trace.contains("Formed Active"));
    assert!(a.trace.lines().skip(1).eq(b.trace.lines().skip(1)));
    assert!(verify(&a.trace, &b.bundle).is_err());
    verify(&a.trace, &a.bundle).unwrap();
    for key in [
        "cluster ",
        "environment ",
        "open ",
        "return ",
        "unused=",
        "derive ",
        "members=",
    ] {
        assert!(verify(&a.trace.replacen(key, "?", 1), &a.bundle).is_err())
    }
    assert!(invariants(&a.trace.replacen("spent=", "spent=9", 1), &a.bundle).is_err());
}
#[test]
fn interruption() {
    for stop in ["formation", "computation", "publication"] {
        let r = experiment(
            42,
            "g4-base-collapse",
            Limits {
                stop: Some(stop),
                ..Limits::default()
            },
        )
        .unwrap();
        assert_eq!(r.event, Event::Cancelled);
        assert_eq!(r.m.events, 0);
        verify(&r.trace, &r.bundle).unwrap()
    }
    let r = experiment(
        42,
        "g4-base-collapse",
        Limits {
            candidates: 1,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(r.event, Event::Exhausted);
}
#[test]
fn policies() {
    for arm in [
        "typed",
        "random",
        "radius",
        "complement",
        "hybrid",
        "collapse",
        "permuted",
        "coin",
        "midpoint",
        "detached",
        "shared",
        "direct",
        "spatial",
    ] {
        let r = experiment(137, &format!("g4-base-{arm}"), Limits::default()).unwrap();
        verify(&r.trace, &r.bundle).unwrap();
        if arm == "direct" {
            assert_eq!(r.m.hits, 1);
            assert_eq!(r.m.events, 2)
        }
    }
}
#[test]
fn partial_and_rejected() {
    let r = experiment(
        42,
        "g4-base-collapse",
        Limits {
            coefficients: 48,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(r.phase, Phase::Exhausted);
    assert!(r.m.events >= 1);
    verify(&r.trace, &r.bundle).unwrap();
    let r = experiment(
        42,
        "g4-base-collapse",
        Limits {
            deny: Some("formation"),
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(r.phase, Phase::Exhausted);
    verify(&r.trace, &r.bundle).unwrap();
}
