use genesis::universe::*;
#[test]
fn end_to_end() {
    let r = experiment(42, "base", Limits::default()).unwrap();
    assert_eq!(r.phase, Phase::Completed);
    assert!(r.m.depth >= 2 && r.m.events > 0 && r.m.rejected + r.m.eligible == r.m.encounters);
    verify(&r.trace, &r.bundle).unwrap();
    let mut changed = r.bundle.clone();
    changed[9] ^= 1;
    assert!(verify(&r.trace, &changed).is_err());
    for bad in ["environment", "derive", "eq3v1", "root", "step"] {
        assert!(verify(&r.trace.replacen(bad, "?", 1), &r.bundle).is_err())
    }
    let other = experiment(42, "base", Limits::default()).unwrap();
    assert_ne!(r.bundle, other.bundle);
    assert!(verify(&r.trace, &other.bundle).is_err());
    assert!(r.trace.lines().skip(1).eq(other.trace.lines().skip(1)));
}
#[test]
fn controls() {
    for arm in ARMS {
        let r = experiment(137, arm, Limits::default()).unwrap();
        assert_eq!(r.phase, Phase::Completed);
        if arm == "disabled" {
            assert_eq!(r.m.hits + r.m.events + r.m.prepared, 0)
        }
        verify(&r.trace, &r.bundle).unwrap()
    }
}
#[test]
fn cancelled() {
    for stage in ["physics", "materialization", "computation", "publication"] {
        let r = experiment(
            42,
            "base",
            Limits {
                stop: Some(stage),
                ..Limits::default()
            },
        )
        .unwrap();
        assert_eq!(r.phase, Phase::Cancelled);
        verify(&r.trace, &r.bundle).unwrap();
        assert_eq!(r.m.events, 0);
        assert!(!r.trace.contains("derive"));
    }
}
#[test]
fn exhausted() {
    let l = Limits::default();
    assert!(experiment(42, "base", Limits { bytes: 1, ..l }).is_err());
    for limits in [
        Limits { candidates: 1, ..l },
        Limits {
            coefficients: 1,
            ..l
        },
    ] {
        let r = experiment(42, "base", limits).unwrap();
        assert_eq!(r.phase, Phase::Exhausted);
        verify(&r.trace, &r.bundle).unwrap();
        assert_eq!(r.m.events, 0)
    }
}

#[test]
fn late_exhaustion_preserves_prior_events() {
    let r = experiment(
        42,
        "base",
        Limits {
            candidates: 40,
            ..Limits::default()
        },
    )
    .unwrap();
    assert_eq!(r.phase, Phase::Exhausted);
    assert_eq!(r.m.events, 5);
    verify(&r.trace, &r.bundle).unwrap();
}
#[test]
fn invalid_references_and_objective_misses() {
    let r = experiment(42, "base", Limits::default()).unwrap();
    assert_eq!(r.m.hits, 0);
    assert!(r.m.events > 0);
    assert!(verify(&r.trace, &r.bundle[..r.bundle.len() - 1]).is_err());
    let mut swapped = r.bundle.clone();
    swapped[40] ^= 1;
    assert!(verify(&r.trace, &swapped).is_err());
    assert!(verify(&r.trace.replace("depth=2", "depth=1"), &r.bundle).is_err());
}
