#![forbid(unsafe_code)]
mod continuous;
mod flow7;
mod inherit9;
mod orbit16;
mod portable;
mod select8;
mod space17;
use super::*;
mod dag;
use crate::{
    kernel::Units,
    knowledge::{Environment, Registry},
    universe::local_snapshot,
};
use std::io::Read;
pub fn run(mode: &str) -> Result<()> {
    if matches!(mode, "space17" | "portable18" | "many18") {
        let mut data = buffer(32769)?;
        std::io::stdin()
            .lock()
            .take(32769)
            .read_to_end(&mut data)
            .map_err(|_| "read")?;
        if data.len() > 32768 {
            return Err("packet");
        }
        return match mode {
            "portable18" => portable::run(&data),
            "many18" => portable::many(&data),
            _ => space17::run(&data),
        };
    }
    let mut raw = [0; 4097];
    let mut n = 0;
    let mut stream = std::io::stdin().lock();
    while n < raw.len() {
        let k = stream.read(&mut raw[n..]).map_err(|_| "packet")?;
        if k == 0 {
            break;
        }
        n += k
    }
    let raw = &raw[..n];
    if mode == "rank17" && n > 4096 {
        return Err("packet");
    }
    match mode {
        "law19" => dag::relationship(raw),
        "identity19" => dag::identities(raw),
        "flow7" => flow7::run(raw),
        "continuous" => continuous::run(raw),
        "orbit16" => orbit16::run(raw),
        "birth15" => root(10000, |lease, start, out| {
            let (rows, n, draws) = crate::universe::family::capture::transform(raw)?;
            write!(out, "B15 {} {}", draws[0], draws[1]).map_err(|_| "trace")?;
            for row in &rows[..n] {
                for value in row {
                    write!(out, " {value}").map_err(|_| "trace")?;
                }
            }
            lease.charge(0)?;
            writeln!(out, " 10000 {} {}", rss()?, start.elapsed().as_nanos()).map_err(|_| "trace")
        }),
        "rank17" => select8::study(raw, true),
        "select8" => select8::run(raw),
        "inherit9" => inherit9::run(raw),
        _ => Err("mode"),
    }
}
#[test]
fn denied() {
    assert!(root(1, |b, _, _| b.charge(1)).is_err());
    assert!(root(LIMIT + 1, |_, _, _| panic!()).is_err());
    assert!(
        root(5, |b, _, out| {
            out.push(1);
            b.cancel();
            Ok(())
        })
        .is_err()
    );
}
