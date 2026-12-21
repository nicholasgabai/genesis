use crate::Result;
use std::io::Read;
pub(crate) fn rss() -> Result<usize> {
    let mut data = String::new();
    std::fs::File::open("/proc/self/status")
        .map_err(|_| "rss")?
        .take(16384)
        .read_to_string(&mut data)
        .map_err(|_| "rss")?;
    data.lines()
        .find(|s| s.starts_with("VmHWM:"))
        .and_then(|s| s.split_whitespace().nth(1))
        .and_then(|v| v.parse().ok())
        .ok_or("rss")
}
