//! Platforms that do not relay terminal output: the status line stays down while compile-time
//! code calls foreign code.
use super::Forward;

pub(crate) fn install(_forward: Forward) -> std::io::Result<bool> {
    Ok(false)
}

pub(crate) fn active() -> bool {
    false
}

pub(crate) fn release() {
}

pub(crate) fn release_now() {
}

pub(crate) fn write_relayed(_real: i32, _bytes: &[u8]) {
}

pub(crate) fn write_status(text: &str) {
    use std::io::Write;
    let mut err = std::io::stderr().lock();
    let _ = err.write_all(text.as_bytes());
    let _ = err.flush();
}
