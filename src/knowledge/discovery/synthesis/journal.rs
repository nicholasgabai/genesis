//! Bounded sidecar. Linux locking and directory-fd pattern from G7.
use super::*;
use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::Read,
    os::{
        fd::AsRawFd,
        unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt},
    },
    path::Path,
};
type Outcome<T> = std::io::Result<T>;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const NOFOLLOW: i32 = 0o100000;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const NOFOLLOW: i32 = 0o400000;
fn checksum(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for x in bytes {
        a = (a + u32::from(*x)) % 65521;
        b = (a + b) % 65521
    }
    (b << 16) | a
}
fn check(ok: bool) -> Outcome<()> {
    if ok {
        Ok(())
    } else {
        Err(std::io::Error::other("journal"))
    }
}
fn read_file(base: &Path) -> Outcome<String> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(NOFOLLOW | 0o4000)
        .open(base.join("records"))
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e),
    };
    let m = file.metadata()?;
    check(m.is_file() && m.nlink() == 1 && m.len() <= 32768 && m.mode() & 0o077 == 0)?;
    let mut raw = String::new();
    file.take(32769).read_to_string(&mut raw)?;
    check(!raw.is_empty() && raw.len() <= 32768)?;
    Ok(raw)
}
pub(in crate::knowledge::discovery::synthesis) fn seal(body: &str) -> String {
    format!(
        "P1 S1 {:08x}\n{body}\n",
        checksum(format!("{body}\n").as_bytes())
    )
}
pub(in crate::knowledge::discovery::synthesis) fn projection(old: &str) -> Outcome<&str> {
    if old.is_empty() {
        return Ok("");
    }
    let (_, data) = old
        .split_once('\n')
        .ok_or(std::io::ErrorKind::InvalidData)?;
    let body = data
        .strip_suffix('\n')
        .ok_or(std::io::ErrorKind::InvalidData)?;
    check(!body.is_empty() && body.len() <= 3500 && seal(body) == old)?;
    Ok(body)
}
pub(in crate::knowledge::discovery::synthesis) fn transaction(
    name: &str,
    b: &mut Budget,
    action: &str,
    update: impl FnOnce(&str, &mut Budget) -> Outcome<Option<String>>,
) -> Outcome<String> {
    measured(name, b, action, update, &mut Sync::default())
}
#[derive(Default)]
pub(in crate::knowledge::discovery::synthesis) struct Sync {
    pub calls: usize,
    pub ns: u128,
}
impl Sync {
    fn flush(&mut self, file: &File) -> Outcome<()> {
        let start = Instant::now();
        file.sync_all()?;
        self.calls += 1;
        self.ns += start.elapsed().as_nanos();
        Ok(())
    }
}
pub(in crate::knowledge::discovery::synthesis) fn measured(
    name: &str,
    b: &mut Budget,
    action: &str,
    update: impl FnOnce(&str, &mut Budget) -> Outcome<Option<String>>,
    stats: &mut Sync,
) -> Outcome<String> {
    check(
        (1..=24).contains(&name.len())
            && name.bytes().all(|c| c.is_ascii_alphanumeric())
            && std::env::current_dir()? == Path::new(env!("CARGO_MANIFEST_DIR")),
    )?;
    let dir_name = format!(".harvest-S1-{name}");
    match DirBuilder::new().mode(0o700).create(&dir_name) {
        Ok(()) => stats.flush(&File::open(".")?)?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
        Err(e) => return Err(e),
    }
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(NOFOLLOW | 0o4000 | (NOFOLLOW >> 1))
        .open(dir_name)?;
    dir.try_lock()?;
    check(dir.metadata()?.mode() & 0o077 == 0)?;
    let base = std::path::PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()));
    for (i, v) in fs::read_dir(&base)?.enumerate() {
        let e = v?;
        let m = e.metadata()?;
        check(
            i < 9
                && (e.file_name() == "records"
                    || (0..8)
                        .any(|k| e.file_name() == std::ffi::OsString::from(format!("pending{k}"))))
                && m.is_file()
                && m.nlink() == 1
                && m.mode() & 0o077 == 0
                && m.len() <= 32768,
        )?;
    }
    let old = read_file(&base)?;
    let Some(proposed) = update(&old, b)? else {
        if action != "read" && !old.contains("\nF12.1/") {
            stats.flush(&dir)?;
        }
        return Ok(old);
    };
    check(proposed.len() <= 32768)?;
    for i in 0..8 {
        let p = base.join(format!("pending{i}"));
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(NOFOLLOW)
            .open(&p)
        {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        file.write_all(proposed.as_bytes())?;
        stats.flush(&file)?;
        if action == "interrupt" {
            std::process::exit(86)
        }
        b.charge(0).map_err(std::io::Error::other)?;
        fs::rename(p, base.join("records"))?;
        if action == "renamed" {
            std::process::exit(86)
        }
        stats.flush(&dir)?;
        check(read_file(&base)? == proposed)?;
        return Ok(proposed);
    }
    Err(std::io::Error::other("capacity"))
}
