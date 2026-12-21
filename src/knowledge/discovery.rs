#![forbid(unsafe_code)]
use super::{Budget, channels::study::rss};
use crate::{Result, buffer, dark};
use std::{io::Write, time::Instant};
mod laws;
const LIMIT: usize = 1_000_000;
fn root(
    cost: usize,
    task: impl FnOnce(&mut Budget, Instant, &mut Vec<u8>) -> Result<()>,
) -> Result<()> {
    let (_, start, mut parent) = dark::Batch::new()?.serial(8 << 20, LIMIT)?;
    let mut lease = parent.reserve(cost)?;
    let b = lease.budget();
    b.charge(cost)?;
    let mut out = buffer(128 << 10)?;
    task(b, start, &mut out)?;
    if out.len() > 128 << 10 {
        return Err("trace");
    }
    b.charge(0)?;
    std::io::stdout()
        .lock()
        .write_all(&out)
        .map_err(|_| "publish")
}
#[test]
fn denial() {
    assert!(root(LIMIT + 1, |_, _, _| panic!()).is_err());
    assert!(
        root(20, |b, _, _| {
            b.cancel();
            Ok(())
        })
        .is_err()
    );
}
pub mod synthesis;
