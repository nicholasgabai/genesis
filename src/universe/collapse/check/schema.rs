//! GENESIS3 lexical and lifecycle grammar. Fixed arities bound each record.
use super::*;
pub(super) struct Header<'a> {
    pub seed: u64,
    pub arm: &'a str,
    pub stage: &'a str,
    pub category: &'a str,
    pub cap: usize,
    pub candidates: usize,
}
fn natural(s: &str) -> Result<usize> {
    require(
        s.len() <= 20 && (s == "0" || !s.starts_with('0')) && s.bytes().all(|c| c.is_ascii_digit()),
    )?;
    s.parse().map_err(|_| BAD)
}
fn fields(l: &str, skip: usize, pattern: &str) -> Result<()> {
    let mut it = l.split(' ').skip(skip);
    for k in pattern.split_whitespace() {
        let v = it.next().ok_or(BAD)?;
        if k == "#" {
            natural(v)?;
            continue;
        }
        if let Some(literal) = k.strip_prefix(':') {
            require(v == literal)?;
            continue;
        }
        let (key, x) = v.split_once('=').ok_or(BAD)?;
        if let Some(f) = k.strip_prefix('~') {
            let y = crate::finite(x.parse().map_err(|_| BAD)?)?;
            require(key == f && (0.0..=1.).contains(&y) && y.to_string() == x)?;
        } else {
            require(key == k && natural(x)? <= crate::kernel::MAX_BYTES)?;
        }
    }
    require(it.next().is_none())
}
pub(super) fn parse(t: &str) -> Result<Header<'_>> {
    require(
        t.len() <= 262144
            && t.ends_with('\n')
            && t.bytes().all(|x| x == 10 || (32..127).contains(&x)),
    )?;
    let mut lines = t.lines();
    let h = lines.next().ok_or(BAD)?;
    let seed = natural(part(h, 1)?)? as u64;
    let arm = part(h, 2)?;
    let p = policy(arm)?.ok_or(BAD)?;
    let ns = part(h, 3)?;
    require(
        ns.len() == 32
            && ns
                .bytes()
                .all(|x| x.is_ascii_hexdigit() && !x.is_ascii_uppercase())
            && h == format!("GENESIS3 {seed} {arm} {ns}"),
    )?;
    let env = lines.next().ok_or(BAD)?;
    require(
        env == format!(
            "environment {} catalog=1 spectral=1 streams=splitmix64v1 inventory=impulses2 population=16 dt=0.0125 softening=0.2 epochs=3",
            Portable::parse(part(env, 1)?)?.hex()
        ),
    )?;
    let limits = lines.next().ok_or(BAD)?;
    let bytes = natural(part(limits, 1)?)?;
    let candidates = natural(part(limits, 2)?)?;
    let cap = natural(part(limits, 3)?)?;
    let stop = part(limits, 4)?;
    let deny = part(limits, 5)?;
    for x in [stop, deny] {
        super::super::super::harvest::stage_arg(Some(x))?;
    }
    require(
        bytes >= RESERVE && limits == format!("limits {bytes} {candidates} {cap} {stop} {deny}"),
    )?;
    let mut tail = t.lines().rev();
    let end = tail.next().ok_or(BAD)?;
    let ev = tail.next().ok_or(BAD)?;
    let ledger = tail.next().ok_or(BAD)?;
    let category = part(ev, 1)?;
    let stage = val(ev, "stage")?;
    let reason = end.split_once(" population=").ok_or(BAD)?.0;
    require(matches!(
        (category, reason),
        ("Cancelled", "end Cancelled cancelled")
            | ("EpochLimit", "end Completed epoch-limit")
            | ("NoEligible", "end Completed no-eligible")
            | (
                "Exhausted",
                "end Exhausted budget: stage"
                    | "end Exhausted budget: coefficients"
                    | "end Exhausted budget: candidates"
            )
            | ("Numerical", "end Failed numerical failure")
            | ("Invalid", "end Failed invalid candidate")
    ))?;
    if matches!(category, "Numerical" | "Invalid") {
        require(
            (deny, stage)
                == if category == "Numerical" {
                    ("late-numerical", "reference")
                } else {
                    ("late-invalid", "materialization")
                },
        )?;
    }
    if reason.ends_with("budget: stage") {
        require(deny.strip_prefix("late-").unwrap_or(deny) == stage)?;
    }
    require(end.matches(" population=").count() == 1 && end.matches(" replay=").count() == 1)?;
    let mut previous = "limits";
    let mut job = 0;
    let mut state = 0;
    let mut summary = false;
    let mut spatial = false;
    let mut structured = false;
    let mut last_step = 0;
    let mut terminal = false;
    let mut activated = false;
    let mut operations: usize = 0;
    let mut commits = 0;

    for (i, l) in lines.enumerate() {
        require(i < 1024 && l.len() <= 2048 && !l.contains("  ") && l.trim() == l)?;
        let tag = part(l, 0)?;
        let mut visits = [false; 10];
        match tag {
            "structure" => visits[0] = true,
            "step" if part(l, 2)? == "0" => {
                visits[1] = true;
                visits[2] = stage != "candidates" || reason.ends_with("budget: candidates");
            }
            "open" => {
                visits[9] = true;
                activated = true;
                operations = 0;
            }
            "outcome" => activated = false,
            "pair" if part(l, 5)? == "derive" => {
                visits[3..=6].fill(true);
                commits += 1;
                operations += 1;
            }
            "pair" if part(l, 5)? == "failed" => {
                let ix = STAGES.iter().position(|&v| v == stage).ok_or(BAD)?;
                require((3..=6).contains(&ix))?;
                visits[3..ix].fill(true);
            }
            _ => (),
        }
        for (j, &v) in visits.iter().enumerate() {
            if v {
                for request in [stop, deny] {
                    let delayed = request.strip_prefix("late-");
                    let armed = commits > usize::from(tag == "pair" && part(l, 5)? == "derive");
                    require(request != STAGES[j] && !(armed && delayed == Some(STAGES[j])))?;
                }
            }
        }
        if terminal {
            require(matches!(
                tag,
                "return"
                    | "attempt"
                    | "outcome"
                    | "dissolve"
                    | "summary"
                    | "ledger"
                    | "event"
                    | "end"
            ))?;
        }
        if summary {
            require(matches!(tag, "spatial" | "ledger" | "event" | "end"))?;
        }
        if matches!(previous, "ledger" | "event" | "end") {
            require(matches!(
                (previous, tag),
                ("ledger", "event") | ("event", "end")
            ))?;
        }
        if previous == "parent" {
            require(tag == "decision")?
        }
        if previous == "decision" {
            require(matches!(tag, "close" | "open"))?
        }
        if previous == "return" {
            require(tag == "outcome")?
        }
        if state == 2 {
            require(matches!(tag, "pair" | "attempt" | "return"))?
        }
        match tag {
            "structure" => {
                require(previous == "limits")?;
                structured = true;
            }
            "root" => require(matches!(previous, "structure" | "root"))?,
            "step" => {
                require(state == 0 && structured)?;
                last_step = num(l, 1)?;
            }
            "graph" => {
                require(
                    num(l, 1)? == last_step && state == 0 && matches!(previous, "step" | "pair"),
                )?;
            }
            "cluster" => {
                require(matches!(previous, "graph" | "cluster"))?;
                fields(l, 1, "# # # age")?;
            }
            "dissolve" => {
                require(state == 0)?;
                fields(l, 1, "# #")?;
            }
            "features" => {
                require(
                    state == 0
                        && matches!(
                            previous,
                            "cluster" | "dissolve" | "features" | "outcome" | "close"
                        ),
                )?;
                fields(
                    l,
                    1,
                    "# # n ~prior_fraction unique ~density ~concentration compatible fresh ~redundancy ~complement remaining",
                )?;
            }
            "parent" => {
                require(previous == "features" && state == 0)?;
                fields(l, 1, "# scheduler spectral bytes operations")?;
            }
            "decision" => {
                require(previous == "parent")?;
                fields(
                    l,
                    1,
                    "# # # :Candidate available slots minimum ~density persistence quota",
                )?;
                job += 1;
                state = 1;
            }
            "close" => {
                require(state == 1 && num(l, 1)? == job)?;
                let why = part(l, 3)?;
                let life = if why == "interruption" {
                    terminal = true;
                    require(stage == "formation")?;
                    if category == "Cancelled" {
                        "Cancelled"
                    } else {
                        "Rejected"
                    }
                } else {
                    "Rejected"
                };
                require(l == format!("close {job} {life} {why} Dissolved"))?;
                state = 0;
            }
            "open" => {
                require(state == 1 && num(l, 1)? == job)?;
                fields(
                    l,
                    1,
                    "# :Formed :Active members :operation=1v1 bytes work :deadline=parent",
                )?;
                state = 2;
            }
            "pair" => {
                require(
                    last_step != 0
                        && num(l, 1)? == last_step
                        && num(l, 3)? < MAX
                        && num(l, 2)? < num(l, 3)?,
                )?;
                let score = natural(part(l, 4)?)?;
                require(score == 0 || matches!(p, "spatial" | "random"))?;
                match part(l, 5)? {
                    "derive" => fields(l, 1, "# # # # :derive # :Add depth ~err work")?,
                    "reject" => {
                        require(state == 0)?;
                        fields(l, 1, "# # # # :reject :sampling :alignment")?;
                    }
                    "failed" => {
                        require(
                            l.split_once(" failed Add ").ok_or(BAD)?.1
                                == reason.splitn(3, ' ').nth(2).ok_or(BAD)?,
                        )?;
                        terminal = true;
                    }
                    _ => return Err(BAD),
                }
            }
            "attempt" => {
                require(state == 2 && previous == "pair")?;
                fields(l, 1, "# work bytes end")?;
            }
            "return" => {
                require(activated && operations == n(l, "published")? && num(l, 1)? == job)?;
                require(state == 2 && previous == "attempt")?;
                fields(l, 4, "published useful spent unused retained :Dissolved")?;
                state = 3;
            }
            "outcome" => {
                require(state == 3)?;
                fields(l, 3, "remaining first second released_bytes retained_bytes")?;
                state = 0;
            }
            "summary" => {
                require(state == 0 && !summary && structured)?;
                summary = true;
                fields(
                    l,
                    1,
                    "formed dissolved transitions candidates admitted rejected local unsuccessful first second build retained",
                )?;
            }
            "spatial" => {
                require(previous == "summary")?;
                spatial = true;
            }
            "ledger" => {
                require(
                    l == ledger
                        && state == 0
                        && (summary
                            || matches!(stage, "initialization" | "physics" | "candidates")),
                )?;
                fields(
                    l,
                    3,
                    "spectral registry validation validation_bytes reservation scheduling",
                )?;
            }
            "event" => {
                require(
                    previous == "ledger"
                        && l == ev
                        && part(l, 2)? == format!("stage={stage}")
                        && part(l, 3)? == format!("reached={}", n(l, "reached")?)
                        && matches!(part(l, 4)?, "observed=true" | "observed=false"),
                )?;
                fields(
                    l,
                    5,
                    "op last attempted completed failed cancelled published_work released unused replay_terms",
                )?;
            }
            "end" => {
                require(
                    previous == "event"
                        && l == end
                        && l.ends_with(&format!(" replay=cosmos.run.{seed}.{arm}")),
                )?;
                let tail = l
                    .split_once("] ")
                    .ok_or(BAD)?
                    .1
                    .split_once(" replay=")
                    .ok_or(BAD)?
                    .0;
                fields(
                    tail,
                    0,
                    "events hits false missed work candidates rejected reference engine bins",
                )?;
            }
            _ => return Err(BAD),
        }
        previous = tag;
    }
    if spatial {
        if stage == "verification" {
            require(stop != "harvest" && deny != "harvest")?;
        }
        if matches!(category, "EpochLimit" | "NoEligible") {
            require(
                stop != "verification"
                    && deny != "verification"
                    && (commits == 0) == (category == "NoEligible"),
            )?;
        }
    }
    require(
        previous == "end"
            && structured == (stage != "initialization")
            && spatial == matches!(stage, "harvest" | "verification"),
    )?;
    Ok(Header {
        seed,
        arm,
        stage,
        category,
        cap,
        candidates,
    })
}
