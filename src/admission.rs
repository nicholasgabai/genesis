//! Cooperative exclusion for workspace binaries. No host process control.
use std::{fs::File, path::Path};

#[cfg(target_os = "linux")]
fn delegated(root: &File) -> bool {
    use std::{fs, os::unix::fs::MetadataExt};
    let Ok(token) = std::env::var("GENESIS_RESEARCH_FD") else {
        return false;
    };
    let Ok(fd) = token.parse::<u32>() else {
        return false;
    };
    let Ok(status) = fs::read_to_string("/proc/self/status") else {
        return false;
    };
    let Some(pid) = status
        .lines()
        .find_map(|s| s.strip_prefix("PPid:")?.trim().parse::<u32>().ok())
    else {
        return false;
    };
    let Ok(actual) = fs::metadata(format!("/proc/{pid}/fd/{fd}")) else {
        return false;
    };
    let Ok(expected) = root.metadata() else {
        return false;
    };
    if (actual.dev(), actual.ino()) != (expected.dev(), expected.ino()) {
        return false;
    }
    let Ok(info) = fs::read_to_string(format!("/proc/{pid}/fdinfo/{fd}")) else {
        return false;
    };
    info.lines().any(|line| {
        line.starts_with("lock:")
            && line
                .split_whitespace()
                .skip(2)
                .take(3)
                .eq(["FLOCK", "ADVISORY", "WRITE"])
    })
}
#[cfg(not(target_os = "linux"))]
fn delegated(_: &File) -> bool {
    false
}

pub fn enter(worker: bool) -> File {
    let gate = File::open(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap_or_else(|_| deny());
    if !(gate.try_lock_shared().is_ok() || worker && delegated(&gate)) {
        deny()
    }
    gate
}
fn deny() -> ! {
    eprintln!("research scope busy or unavailable");
    std::process::exit(73)
}
