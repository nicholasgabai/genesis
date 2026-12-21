//! Independent finite-domain certificates, then complementary ledger replay.
use super::*;
fn parse(s: &str) -> Result<usize> {
    let n = s.parse::<usize>().map_err(|_| BAD)?;
    ensure(n <= TOTAL && n.to_string() == s)?;
    Ok(n)
}
fn row<const K: usize>(s: Option<&str>) -> Result<[&str; K]> {
    let mut it = s.ok_or(BAD)?.split(' ');
    let a = std::array::from_fn(|_| it.next().unwrap_or(""));
    ensure(it.next().is_none() && a.iter().all(|x| !x.is_empty()))?;
    Ok(a)
}
pub(super) fn independent(text: &str) -> Result<(u64, &str, &str, [u8; 16])> {
    ensure(text.len() <= 2048 && text.is_ascii() && text.ends_with('\n') && !text.contains('\r'))?;
    let mut rows = text.lines();
    let [
        tag,
        ns,
        seed,
        case,
        arm,
        version,
        work,
        setup,
        parents,
        roots,
        negative,
    ] = row(rows.next())?;
    let namespace = u128::from_str_radix(ns, 16).map_err(|_| BAD)?;
    let s = seed.parse::<u64>().map_err(|_| BAD)?;
    ensure(
        ns == format!("{namespace:032x}")
            && s.to_string() == seed
            && tag == "G6v1"
            && CASES.contains(&case)
            && ARMS6.contains(&arm)
            && version == "eq1.add1.sm1"
            && roots == "impulses2",
    )?;
    let offset = match (arm, parents, negative) {
        ("merge", "1+2", "strong6:unsupported") => 3,
        ("child", "1", "-") => 2,
        ("cache", "flat", "-") => 1,
        ("cold" | "starts" | "independent" | "indexed", "root", "-") => 1,
        _ => return Err(BAD),
    };
    let mut sum = parse(work)? + parse(setup)?;
    ensure(parse(work)? <= 921800 && parse(setup)? <= 30256 && parse(setup)? >= 256)?;
    let mut refund = 0;
    for i in 0..2 {
        let [
            d,
            id,
            draw,
            env,
            selected,
            rejected,
            path,
            value,
            cost,
            first,
            bytes,
            hit,
        ] = row(rows.next())?;
        let n = Streams::new(s, "base").draw(4 + i);
        let mass = (n % 31 + 1) as f64;
        let x = ((n >> 8) % 13 + 1) as f64;
        let mut e = Environment::classical(Normalized);
        let (ops, y) = match case {
            "strong" => {
                e.physical.model = Some(Model::StrongField);
                ("denied", None)
            }
            "flat" => {
                e.physical.sphere = Some(false);
                ("denied", None)
            }
            "speed" => ("5v1.", Some(5. * x)),
            "alternate" => ("7v1.", Some(12.5 * x * x * mass)),
            "density" => (
                "1v1.2v1.",
                Some(0.75 * mass / (std::f64::consts::PI * x * x * x)),
            ),
            _ => {
                if case == "changed" {
                    e.numerical.tolerance = 1e-11
                }
                ("6v1.", Some(12.5 * x * x * mass))
            }
        };
        ensure(
            d == "D"
                && parse(id)? == offset + i
                && draw == n.to_string()
                && env == e.encode()?.hex()
                && path == ops,
        )?;
        let candidate = matches!(arm, "merge" | "cache" | "child")
            && case != "speed"
            && !(arm == "child" && matches!(case, "flat" | "density"));
        let reuse = candidate && matches!(case, "energy" | "density");
        let expected = match arm {
            "cold" => "scan",
            "indexed" => "index",
            "independent" => "two",
            "starts" if n.is_multiple_of(2) => "index-scan",
            "starts" => "scan-index",
            _ if reuse => "reuse",
            _ => "backward",
        };
        ensure(selected == expected && parse(rejected)? == usize::from(candidate && !reuse))?;
        let used = parse(cost)?;
        let first = parse(first)?;
        ensure((4104..=SLICE).contains(&used) && parse(bytes)? > 0 && first <= used - 4096)?;
        if let Some(v) = y {
            let bits = u64::from_str_radix(value, 16).map_err(|_| BAD)?;
            ensure(
                first > 0
                    && value == format!("{bits:016x}")
                    && (v - f64::from_bits(bits)).abs() <= 1e-12 * v.max(1.),
            )?
        } else {
            ensure(value == "-" && first == 0)?
        }
        let h = parse(hit)?;
        ensure(h == 0 || (16..31).contains(&h))?;
        sum += used;
        refund += SLICE - used;
    }
    let [end, charged, left, released] = row(rows.next())?;
    ensure(
        end == "End"
            && rows.next().is_none()
            && parse(charged)? == sum
            && parse(left)? + sum == TOTAL
            && parse(released)? == refund,
    )?;
    Ok((s, case, arm, namespace.to_be_bytes()))
}
pub fn verify_family(text: &str) -> Result<()> {
    let (s, case, arm, ns) = independent(text)?;
    ensure(receipt(s, case, arm, Some(ns))?.record == text)
}
