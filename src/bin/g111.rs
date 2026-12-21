#![forbid(unsafe_code)]
fn main() -> genesis::Result<()> {
    let _scope = genesis::admission::enter(true);
    let mut args = std::env::args_os().skip(1);
    if args.len() != 1 {
        return Err("mode");
    }
    genesis::knowledge::discovery::synthesis::run(
        args.next()
            .and_then(|a| a.into_string().ok())
            .as_deref()
            .ok_or("mode")?,
    )
}
