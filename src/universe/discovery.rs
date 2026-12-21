//! A target-blind G4 trajectory and conventional pair search share the impulse inventory.
use super::*;
use crate::kernel::Units;
pub const METHODS: [&str; 8] = [
    "spatial",
    "random",
    "collapse",
    "permuted",
    "complement",
    "pairs",
    "index",
    "oracle",
];
pub const TASKS: [&str; 3] = ["mixed", "duplicate", "absent"];
#[derive(Debug)]
pub struct Discovery {
    pub target: [usize; 2],
    pub answer: Option<(usize, usize, usize)>,
    pub candidates: usize,
    pub publications: usize,
    pub structure: usize,
    pub work: usize,
    pub validation: usize,
    pub bytes: usize,
    pub elapsed: u128,
    pub verification: u128,
}
fn impulse(i: usize) -> [f64; N] {
    let mut a = [0.; N];
    a[if i == 12 { 11 } else { i }] = 1.;
    a
}
fn pattern(seed: u64, task: &str) -> Result<([usize; 2], [f64; N])> {
    let mut rng = Streams::new(seed, "g5");
    let a = rng.draw(2) as usize % 13;
    let b = (a + 1 + rng.draw(2) as usize % 12) % 13;
    let keys = match task {
        "mixed" => [a, b],
        "duplicate" => [11, 12],
        "absent" => [a, 15],
        _ => return Err("task"),
    };
    let x = impulse(keys[0]);
    let y = impulse(keys[1]);
    Ok((keys, std::array::from_fn(|k| x[k] + y[k])))
}
pub fn discover(seed: u64, task: &str, method: &str) -> Result<Discovery> {
    let start = Instant::now();
    if !METHODS.contains(&method) {
        return Err("unknown method");
    }
    let (keys, goal) = pattern(seed, task)?;
    let mut d = Discovery {
        target: keys,
        answer: None,
        candidates: 0,
        publications: 0,
        structure: 0,
        work: 0,
        validation: 0,
        bytes: 0,
        elapsed: 0,
        verification: 0,
    };
    if matches!(method, "pairs" | "index" | "oracle") {
        let mut lab = Lab::new(N, Meter::new(200000, WALL))?;
        let env = lab.intern(Environment::classical(Units::Normalized))?;
        let mut ids = buffer(15)?;
        let mut index = [0u16; N];
        for i in 0..15 {
            let mut meta = Metadata::pattern();
            if i >= 13 {
                meta.rate = Some(128.)
            }
            let x = impulse(i);
            ids.push(lab.insert(Dataset(i as u64, 1), env, meta, &x, "impulse")?);
            if method == "index" && i < 13 {
                for (k, &v) in x.iter().enumerate() {
                    if v > 0. {
                        index[k] |= 1 << i
                    }
                }
                d.structure += N;
            }
        }
        let mut pairs = buffer(105)?;
        match method {
            "oracle" => {
                if keys[1] != 15 {
                    pairs.push((keys[0].min(keys[1]), keys[0].max(keys[1])))
                }
            }
            "index" => {
                let mut candidates = 0;
                for (k, &x) in goal.iter().enumerate() {
                    if x > 0. {
                        candidates |= index[k]
                    }
                }
                d.structure += N;
                for i in 0..13 {
                    if candidates & (1 << i) != 0 {
                        for j in i + 1..13 {
                            if candidates & (1 << j) != 0 {
                                pairs.push((i, j))
                            }
                        }
                    }
                }
            }
            _ => {
                for i in 0..15 {
                    for j in i + 1..15 {
                        pairs.push((i, j))
                    }
                }
            }
        }
        d.structure += pairs.len();
        let mut last = ids[14];
        for &(i, j) in &pairs {
            d.candidates += 1;
            let (x, y) = (ids[i], ids[j]);
            if lab.eligible(x, y, Operation::Add).is_err()
                || lab.get(x)?.metadata().rate != Some(256.)
            {
                continue;
            }
            let (a, b) = (lab.get(x)?.samples(), lab.get(y)?.samples());
            if !a.iter().zip(b).zip(goal).all(|((&v, &w), g)| v + w == g) {
                continue;
            }
            let out = lab.interact(1, Dataset(16, 1), x, y, Operation::Add)?;
            let signal = lab.get(out)?;
            if !signal
                .samples()
                .iter()
                .zip(goal)
                .all(|(x, y)| (x - y).abs() <= 1e-10)
            {
                return Err("reference");
            }
            last = out;
            d.answer = Some((16, i, j));
            d.publications = 1;
            break;
        }
        let before = Instant::now();
        let wire = lab.export_bytes(last)?;
        let mut validator = Lab::new(N, Meter::new(200000, WALL.saturating_sub(start.elapsed())))?;
        validator.import_bytes(&wire, &wire, &["impulse"], || false)?;
        d.validation = validator.costs().work;
        d.verification = before.elapsed().as_nanos();
        d.bytes = lab.bytes()
            + 2 * validator.bytes()
            + 3 * wire.capacity()
            + ids.capacity() * size_of::<Handle>()
            + pairs.capacity() * size_of::<(usize, usize)>()
            + size_of_val(&index);
        d.work = lab.costs().work + d.structure + d.validation + 32 * d.candidates;
    } else {
        let arm = format!("g4-base-{method}");
        let r = experiment(seed, &arm, Limits::default())?;
        let before = Instant::now();
        // The experiment includes the independent verifier, exact GLB reimport and audit tariff.
        d.answer = collapse::score(&r.trace, &r.bundle, &goal)?;
        d.verification = before.elapsed().as_nanos();
        let number = |prefix: &str, key: &str| {
            r.trace
                .lines()
                .find(|l| l.starts_with(prefix))
                .and_then(|l| l.split_whitespace().find_map(|s| s.strip_prefix(key)))
                .and_then(|x| x.parse().ok())
                .ok_or("receipt")
        };
        d.structure = number("summary ", "build=")?;
        d.validation = number("ledger ", "validation=")? + 30000;
        d.bytes = r.m.engine + number("ledger ", "validation_bytes=")?;
        d.work = r.m.work;
        d.candidates = r.m.candidates;
        d.publications = r.m.events;
    }
    // Fixed postprocessing slice for the independent target evaluator. Every
    // eligible sum has exactly two leaves because all roots have unit L1 mass.
    d.work = d.work.checked_add(4096).ok_or("work")?;
    if d.work > 1000000
        || d.bytes > RESERVE
        || d.candidates > 279
        || d.publications > 15
        || start.elapsed() >= WALL
    {
        return Err("shared budget");
    }
    if let Some((_, i, j)) = d.answer
        && (i >= j
            || j >= 13
            || !impulse(i)
                .iter()
                .zip(impulse(j))
                .zip(goal)
                .all(|((&x, y), z)| x + y == z))
    {
        return Err("false match");
    }
    d.elapsed = start.elapsed().as_nanos();
    Ok(d)
}
