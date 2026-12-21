//! D181.1 is a proposal-only interface. The issuer binds the opaque dependency
//! digest and checks returned fields independently. No worker-side publication.
use super::*;
const HEADER: usize = 72;
struct Task<'a> {
    head: &'a [u8],
    data: &'a [u8],
    n: usize,
    ticks: usize,
    cost: usize,
}
fn parse(raw: &[u8]) -> Result<Vec<Task<'_>>> {
    let (&count, mut tail) = raw.split_first().ok_or("count")?;
    if !(1..=8).contains(&count) || raw.len() > 32768 {
        return Err("size");
    }
    let mut tasks: Vec<Task<'_>> = buffer(count as usize)?;
    let mut work = 0;
    for _ in 0..count {
        let (h, rest) = tail.split_at_checked(HEADER).ok_or("header")?;
        let word = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
        let short = |i: usize| u16::from_le_bytes([h[i], h[i + 1]]) as usize;
        let (n, ticks) = (short(36), short(34));
        let orbit = h[5] == 5;
        if &h[..5] != b"D181\x01"
            || !matches!(h[5], 0 | 2..=5)
            || h[6] != 3
            || h[7] > 1
            || word(8) == 0
            || word(12) == 0
            || word(28) != 8 << 20
            || short(32) != 30000
            || short(38) != 1
            || h[40..].iter().all(|&x| x == 0)
            || tasks
                .iter()
                .any(|t| t.head[8..12] == h[8..12] || t.head[12..16] != h[12..16])
        {
            return Err("contract");
        }
        let (length, cost) = if orbit {
            if n != 4 || ticks != 8 || h[7] != 0 {
                return Err("orbit");
            }
            (120, 10000)
        } else {
            if !(2..=256).contains(&n)
                || !matches!(ticks, 8 | 16 | 32 | 64 | 128)
                || (count > 1 && n > 16)
            {
                return Err("scope");
            }
            (40 * n, 500000)
        };
        work += cost;
        if word(24) != cost as u32 || work > 1_000_000 {
            return Err("reservation");
        }
        let (data, next) = rest.split_at_checked(length).ok_or("state")?;
        tasks.push(Task {
            head: h,
            data,
            n,
            ticks,
            cost,
        });
        tail = next;
    }
    if !tail.is_empty() {
        return Err("surplus");
    }
    Ok(tasks)
}
pub(super) fn run(raw: &[u8]) -> Result<()> {
    let tasks = parse(raw)?;
    root(tasks.iter().map(|t| t.cost).sum(), |lease, start, out| {
        for t in tasks {
            lease.charge(0)?;
            let clock = Instant::now();
            let mut index = 0;
            let mut next = || {
                let k = if t.head[7] == 1 {
                    index % 5 * t.n + index / 5
                } else {
                    index
                };
                index += 1;
                crate::finite(f64::from_le_bytes(
                    t.data[k * 8..k * 8 + 8].try_into().map_err(|_| "length")?,
                ))
            };
            out.extend_from_slice(t.head);
            if t.head[5] == 5 {
                let mut z = [0.; 15];
                for x in &mut z {
                    *x = next()?;
                }
                out.extend_from_slice(&(clock.elapsed().as_nanos() as u64).to_le_bytes());
                orbit16::score(z, lease, start, out)?;
            } else {
                let state = space17::load(t.n, t.head[5], t.ticks, &mut next)?;
                out.extend_from_slice(&(clock.elapsed().as_nanos() as u64).to_le_bytes());
                space17::advance(state, lease, start, out)?;
            }
        }
        Ok(())
    })
}
pub(super) fn many(raw: &[u8]) -> Result<()> {
    let count = raw.split(|&c| c == 10).count();
    if count > 8 {
        return Err("width");
    }
    root(10000 * count, |lease, start, out| {
        for row in raw.split(|&c| c == 10) {
            orbit16::score(orbit16::receive(row)?, lease, start, out)?;
        }
        Ok(())
    })
}
#[test]
fn reject_before_launch() {
    for n in 0..=73 {
        assert!(parse(&[1; 73][..n]).is_err());
    }
    assert!(many(&[10; 8]).is_err());
}
