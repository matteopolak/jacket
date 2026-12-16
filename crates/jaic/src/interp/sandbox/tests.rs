//! Unit tests of the sandbox host, calling its libc procedures directly.
use std::sync::Arc;

use super::guest::read_u32;
use super::*;

mod mappings;
mod windows;

// The Linux open flags the tests' programs pass.
const O_WRONLY: u64 = 1;

const O_RDWR: u64 = 2;
const O_CREAT: u64 = 0o100;
const O_EXCL: u64 = 0o200;
const O_TRUNC: u64 = 0o1000;
const O_APPEND: u64 = 0o2000;

fn sig() -> ir::Sig {
    ir::Sig {
        params: vec![],
        returns: vec![],
        conv: ir::Conv::C,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    }
}

/// A sandbox host whose stand-ins, called directly by the test, reach host memory.
fn host() -> SandboxHost {
    super::guest::use_host_memory();
    let mut host = SandboxHost {
        cwd: "/tmp".to_string(),
        ..Default::default()
    };

    host.fs.dirs.insert("/tmp".to_string());
    host
}

/// A zero-terminated UTF-16 string.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn call(host: &mut SandboxHost, symbol: &str, args: &[u64]) -> u64 {
    host.foreign(symbol, args, &sig())
        .unwrap_or_else(|| panic!("{symbol} is not provided"))
        .unwrap()[0]
}

fn errno(host: &SandboxHost) -> u32 {
    read_u32(host.errno_cell)
}

#[test]
fn sysconf_queries_follow_the_programs_posix_target() {
    use crate::target::TargetOs;

    let mut h = host();

    for (os, page, configured, online) in [
        (TargetOs::MacOS, 29, 57, 58),
        (TargetOs::Linux, 30, 83, 84),
        (TargetOs::Wasm, 30, 83, 84),
    ] {
        h.set_file_target(os);
        assert_eq!(
            call(&mut h, "sysconf", &[page]),
            super::virtual_memory::page_size(),
            "{os:?}"
        );
        assert_eq!(call(&mut h, "sysconf", &[configured]), 1, "{os:?}");
        assert_eq!(call(&mut h, "sysconf", &[online]), 1, "{os:?}");
        assert_eq!(call(&mut h, "sysconf", &[u64::MAX]), u64::MAX);
        assert_eq!(errno(&h), EINVAL as u32);
    }
}

#[test]
fn process_creation_and_shared_memory_are_refused() {
    let mut h = host();

    for symbol in [
        "fork",
        "vfork",
        "pipe",
        "pipe2",
        "socketpair",
        "execv",
        "execve",
        "execvp",
        "shm_open",
        "shm_unlink",
    ] {
        assert_eq!(call(&mut h, symbol, &[0, 0, 0]), u64::MAX, "{symbol}");
        assert_eq!(errno(&h), EPERM as u32, "{symbol}");
    }

    // posix_spawn returns the error number itself.
    assert_eq!(call(&mut h, "posix_spawn", &[0, 0, 0, 0, 0, 0]), EPERM);
    assert_eq!(call(&mut h, "posix_spawnp", &[0, 0, 0, 0, 0, 0]), EPERM);
}

#[test]
fn darwin_error_and_realpath_names_are_served() {
    let mut h = host();
    let cell = call(&mut h, "__error", &[]);

    assert_ne!(cell, 0);
    assert_eq!(cell, call(&mut h, "__errno_location", &[]));
}

#[test]
fn c_numeric_strtof_rounds_the_decimal_directly_to_binary32() {
    let mut h = host();
    let text = b"1.0000000596046447753906250000000000000001!\0";
    let mut end = 0u64;
    let bits = call(
        &mut h,
        "strtof",
        &[text.as_ptr() as u64, (&raw mut end) as u64],
    );

    assert_eq!(bits, 0x3f80_0001);
    assert_eq!(end, text.as_ptr() as u64 + text.len() as u64 - 2);
}

#[test]
fn c_numeric_hexadecimal_and_nan_payloads_preserve_endptr() {
    let mut h = host();

    for (text, expected, consumed) in [
        (b"0x1.8p+2suffix\0".as_slice(), 6.0f64.to_bits(), 8),
        (b"nan(payload)tail\0".as_slice(), f64::NAN.to_bits(), 12),
    ] {
        let mut end = 0u64;

        assert_eq!(
            call(
                &mut h,
                "strtod",
                &[text.as_ptr() as u64, (&raw mut end) as u64]
            ),
            expected
        );
        assert_eq!(end, text.as_ptr() as u64 + consumed);
    }
}

#[test]
fn c_numeric_range_errors_set_errno_and_success_does_not_clear_it() {
    let mut h = host();

    call(&mut h, "__errno_location", &[]);
    let text = b"1e9999\0";

    assert_eq!(
        call(&mut h, "strtod", &[text.as_ptr() as u64, 0]),
        f64::INFINITY.to_bits()
    );
    assert_eq!(errno(&h), 34);
    let text = b"7\0";

    assert_eq!(
        call(&mut h, "strtod", &[text.as_ptr() as u64, 0]),
        7.0f64.to_bits()
    );
    assert_eq!(errno(&h), 34);
}

#[test]
fn c_numeric_locale_queries_and_unsupported_locales_stay_in_the_sandbox() {
    let mut h = host();

    assert_ne!(call(&mut h, "setlocale", &[6, 0]), 0);
    let c = b"C\0";

    assert_ne!(call(&mut h, "setlocale", &[6, c.as_ptr() as u64]), 0);
    let other = b"de_DE.UTF-8\0";

    assert_eq!(call(&mut h, "setlocale", &[6, other.as_ptr() as u64]), 0);
    let text = b"1,5\0";
    let mut end = 0u64;

    assert_eq!(
        call(
            &mut h,
            "strtod",
            &[text.as_ptr() as u64, (&raw mut end) as u64]
        ),
        1.0f64.to_bits()
    );
    assert_eq!(end, text.as_ptr() as u64 + 1);
}

/// A zero-terminated C string.
fn cstring(text: &str) -> Vec<u8> {
    text.bytes().chain([0]).collect()
}

fn open(h: &mut SandboxHost, path: &str, flags: u64) -> u64 {
    call(h, "open", &[cstring(path).as_ptr() as u64, flags])
}

fn write_to(h: &mut SandboxHost, fd: u64, text: &[u8]) -> u64 {
    call(h, "write", &[fd, text.as_ptr() as u64, text.len() as u64])
}

fn read_from(h: &mut SandboxHost, fd: u64, size: usize) -> Vec<u8> {
    let mut buf = vec![0u8; size];
    let n = call(h, "read", &[fd, buf.as_mut_ptr() as u64, size as u64]);

    if n == u64::MAX {
        return Vec::new();
    }

    buf.truncate(n as usize);
    buf
}

/// `(mode, size, links)` from `stat`, or the errno of a failed call.
#[allow(
    clippy::disallowed_methods,
    reason = "the sandbox's records are read back from host memory"
)]
fn stat_of(h: &mut SandboxHost, symbol: &str, subject: u64) -> Result<(u32, u64, u64), u32> {
    let mut st = [0u8; 144];

    if call(h, symbol, &[subject, st.as_mut_ptr() as u64]) == u64::MAX {
        return Err(errno(h));
    }

    let word = |at: usize| u64::from_le_bytes(st[at..at + 8].try_into().unwrap());
    Ok((word(24) as u32, word(48), word(16)))
}

/// The modification time of `path` as `stat` reports it: seconds and nanoseconds.
#[allow(
    clippy::disallowed_methods,
    reason = "the sandbox's records are read back from host memory"
)]
fn mtime_of(h: &mut SandboxHost, path: &str) -> (u64, u64) {
    let mut st = [0u8; 144];
    let file = cstring(path);

    assert_eq!(
        call(h, "stat", &[file.as_ptr() as u64, st.as_mut_ptr() as u64]),
        0
    );
    let word = |at: usize| u64::from_le_bytes(st[at..at + 8].try_into().unwrap());

    (word(88), word(96))
}

fn size_of_path(h: &mut SandboxHost, path: &str) -> u64 {
    stat_of(h, "stat", cstring(path).as_ptr() as u64).unwrap().1
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn linux_stat_syscalls_reach_the_virtual_file_system() {
    let mut h = host();
    let missing = cstring("nope");
    let mut st = [0u8; 144];

    assert_eq!(
        call(
            &mut h,
            "syscall",
            &[4, missing.as_ptr() as u64, st.as_mut_ptr() as u64]
        ),
        u64::MAX
    );
    let root = cstring("/tmp");

    assert_eq!(
        call(
            &mut h,
            "syscall",
            &[4, root.as_ptr() as u64, st.as_mut_ptr() as u64]
        ),
        0
    );
    assert_eq!(
        call(
            &mut h,
            "syscall",
            &[6, root.as_ptr() as u64, st.as_mut_ptr() as u64]
        ),
        0
    );
}

#[test]
fn file_descriptors_write_read_seek_and_report_errors() {
    let mut h = host();

    assert_eq!(write_to(&mut h, 1, b"out"), 3);
    assert_eq!(write_to(&mut h, 2, b"err"), 3);
    assert_eq!(h.stdout, b"out");
    assert_eq!(h.stderr, b"err");
    assert_eq!(write_to(&mut h, 77, b"x"), u64::MAX);
    assert_eq!(errno(&h), EBADF as u32);

    let fd = open(&mut h, "a.txt", O_CREAT | O_RDWR);

    assert_eq!(fd, 3);
    assert_eq!(write_to(&mut h, fd, b"hello world"), 11);
    assert_eq!(call(&mut h, "lseek", &[fd, 6, 0]), 6);
    assert_eq!(read_from(&mut h, fd, 32), b"world");
    assert_eq!(call(&mut h, "lseek", &[fd, (-5i64) as u64, 1]), 6);
    assert_eq!(call(&mut h, "lseek64", &[fd, (-5i64) as u64, 2]), 6);
    assert_eq!(read_from(&mut h, fd, 2), b"wo");
    // Before the start, or with an unknown origin, the seek fails.
    assert_eq!(call(&mut h, "lseek", &[fd, (-1i64) as u64, 0]), u64::MAX);
    assert_eq!(errno(&h), EINVAL as u32);
    assert_eq!(call(&mut h, "lseek", &[fd, 0, 9]), u64::MAX);
    assert_eq!(call(&mut h, "lseek", &[500, 0, 0]), u64::MAX);

    assert_eq!(call(&mut h, "close", &[fd]), 0);
    assert_eq!(call(&mut h, "close", &[fd]), u64::MAX);
    assert_eq!(errno(&h), EBADF as u32);
    assert_eq!(read_from(&mut h, fd, 4), b"");
    assert_eq!(errno(&h), EBADF as u32);
}

#[test]
fn ftruncate_sets_the_length_and_fsync_checks_the_descriptor() {
    let mut h = host();
    let fd = open(&mut h, "cut", O_CREAT | O_RDWR);

    write_to(&mut h, fd, b"hello world");
    assert_eq!(call(&mut h, "fsync", &[fd]), 0);
    // Shrinking drops the tail and leaves the position where it was.
    assert_eq!(call(&mut h, "ftruncate", &[fd, 5]), 0);
    assert_eq!(call(&mut h, "lseek", &[fd, 0, 1]), 11);
    assert_eq!(call(&mut h, "lseek", &[fd, 0, 2]), 5);
    // Growing fills with zeros.
    assert_eq!(call(&mut h, "ftruncate64", &[fd, 8]), 0);
    assert_eq!(call(&mut h, "lseek", &[fd, 0, 0]), 0);
    assert_eq!(read_from(&mut h, fd, 32), b"hello\0\0\0");
    assert_eq!(call(&mut h, "ftruncate", &[fd, 0]), 0);
    assert_eq!(call(&mut h, "lseek", &[fd, 0, 2]), 0);
    // A negative length, an unknown descriptor and a read-only descriptor fail with the errno C gives.
    assert_eq!(call(&mut h, "ftruncate", &[fd, (-1i64) as u64]), u64::MAX);
    assert_eq!(errno(&h), EINVAL as u32);
    assert_eq!(call(&mut h, "ftruncate", &[500, 0]), u64::MAX);
    assert_eq!(errno(&h), EBADF as u32);
    assert_eq!(call(&mut h, "fsync", &[500]), u64::MAX);
    assert_eq!(errno(&h), EBADF as u32);
    call(&mut h, "close", &[fd]);

    let reader = open(&mut h, "cut", 0);

    assert_eq!(call(&mut h, "ftruncate", &[reader, 0]), u64::MAX);
    assert_eq!(errno(&h), EINVAL as u32);
}

#[test]
fn a_stream_syncs_and_truncates_through_its_descriptor() {
    let mut h = host();
    let (name, mode) = (cstring("stream"), cstring("w+"));
    let file = call(
        &mut h,
        "fopen",
        &[name.as_ptr() as u64, mode.as_ptr() as u64],
    );
    let data = b"abcdef";

    assert_ne!(file, 0);
    call(&mut h, "fwrite", &[data.as_ptr() as u64, 1, 6, file]);
    let fd = call(&mut h, "fileno", &[file]);

    assert_eq!(call(&mut h, "fsync", &[fd]), 0);
    assert_eq!(call(&mut h, "ftruncate", &[fd, 2]), 0);
    assert_eq!(call(&mut h, "fseeko", &[file, 0, 2]), 0);
    assert_eq!(call(&mut h, "ftello", &[file]), 2);
}

#[test]
fn an_exclusive_stream_open_refuses_an_existing_file() {
    let mut h = host();
    let name = cstring("exclusive");
    let (create, exclusive) = (cstring("wx"), cstring("w+bx"));
    let first = call(
        &mut h,
        "fopen",
        &[name.as_ptr() as u64, create.as_ptr() as u64],
    );

    assert_ne!(first, 0);
    let second = call(
        &mut h,
        "fopen",
        &[name.as_ptr() as u64, exclusive.as_ptr() as u64],
    );

    assert_eq!(second, 0);
    assert_eq!(errno(&h), EEXIST as u32);
}

#[test]
fn rename_moves_a_directory_with_everything_in_it() {
    let mut h = host();
    let (a, ab, c, inner) = (cstring("a"), cstring("a/b"), cstring("c"), cstring("c/b"));

    assert_eq!(call(&mut h, "mkdir", &[a.as_ptr() as u64, 0o755]), 0);
    assert_eq!(call(&mut h, "mkdir", &[ab.as_ptr() as u64, 0o755]), 0);
    let fd = open(&mut h, "a/b/file", O_CREAT | O_WRONLY);

    write_to(&mut h, fd, b"kept");
    call(&mut h, "close", &[fd]);
    assert_eq!(
        call(&mut h, "rename", &[a.as_ptr() as u64, c.as_ptr() as u64]),
        0
    );
    let fd = open(&mut h, "c/b/file", 0);

    assert_ne!(fd, u64::MAX);
    assert_eq!(read_from(&mut h, fd, 4), b"kept");
    assert!(!h.fs.is_dir("/tmp/a"));
    assert!(h.fs.is_dir("/tmp/c/b"));
    assert_eq!(open(&mut h, "a/b/file", 0), u64::MAX);
    // A directory does not replace a file or a directory with entries.
    assert_eq!(call(&mut h, "mkdir", &[a.as_ptr() as u64, 0o755]), 0);
    assert_eq!(
        call(&mut h, "rename", &[a.as_ptr() as u64, c.as_ptr() as u64]),
        u64::MAX
    );
    assert_eq!(errno(&h), ENOTEMPTY as u32);
    assert_eq!(
        call(
            &mut h,
            "rename",
            &[c.as_ptr() as u64, inner.as_ptr() as u64]
        ),
        u64::MAX
    );
    assert_eq!(errno(&h), EINVAL as u32);
}

#[test]
fn rename_over_a_directory_fails() {
    let mut h = host();
    let fd = open(&mut h, "file", O_CREAT | O_WRONLY);

    write_to(&mut h, fd, b"x");
    call(&mut h, "close", &[fd]);
    h.fs.dirs.insert("/tmp/folder".to_string());
    let (from, to) = (cstring("file"), cstring("folder"));

    assert_eq!(
        call(
            &mut h,
            "rename",
            &[from.as_ptr() as u64, to.as_ptr() as u64]
        ),
        u64::MAX
    );
    assert_eq!(errno(&h), EISDIR as u32);
    // The file is still where it was.
    assert_ne!(open(&mut h, "file", 0), u64::MAX);
}

#[test]
fn open_flags_decide_creation_truncation_and_access() {
    let mut h = host();

    assert_eq!(open(&mut h, "missing", 0), u64::MAX);
    assert_eq!(errno(&h), ENOENT as u32);
    assert_eq!(open(&mut h, "nodir/file", O_CREAT | O_WRONLY), u64::MAX);
    assert_eq!(errno(&h), ENOENT as u32);

    let fd = open(&mut h, "f", O_CREAT | O_WRONLY);

    write_to(&mut h, fd, b"abcdef");
    call(&mut h, "close", &[fd]);
    assert_eq!(open(&mut h, "f", O_CREAT | O_EXCL | O_WRONLY), u64::MAX);
    assert_eq!(errno(&h), EEXIST as u32);
    assert_eq!(open(&mut h, "/tmp", O_WRONLY), u64::MAX);
    assert_eq!(errno(&h), EISDIR as u32);
    // A directory can be opened for reading.
    assert_ne!(open(&mut h, "/tmp", 0), u64::MAX);

    let append = open(&mut h, "f", O_WRONLY | O_APPEND);

    write_to(&mut h, append, b"!");
    call(&mut h, "close", &[append]);
    let read = open(&mut h, "f", 0);

    assert_eq!(read_from(&mut h, read, 32), b"abcdef!");
    // A read-only descriptor refuses writes.
    assert_eq!(write_to(&mut h, read, b"x"), u64::MAX);
    assert_eq!(errno(&h), EBADF as u32);
    call(&mut h, "close", &[read]);

    // Truncation needs write access.
    open(&mut h, "f", O_TRUNC);
    assert_eq!(size_of_path(&mut h, "f"), 7);
    let truncated = open(&mut h, "f", O_TRUNC | O_WRONLY);

    assert_eq!(size_of_path(&mut h, "f"), 0);
    // A write-only descriptor refuses reads.
    assert_eq!(read_from(&mut h, truncated, 4), b"");
    assert_eq!(errno(&h), EBADF as u32);
}

/// A macOS program's `open` flags and error numbers are Darwin's, not Linux's.
#[test]
fn open_flags_and_errors_follow_the_darwin_target() {
    let mut h = host();

    h.set_file_target(crate::target::TargetOs::MacOS);
    // Darwin's O_CREAT | O_WRONLY; 0x200 is O_TRUNC on Linux.
    let fd = open(&mut h, "made", 0x200 | 1);

    assert_ne!(fd, u64::MAX, "errno {}", errno(&h));
    write_to(&mut h, fd, b"abc");
    call(&mut h, "close", &[fd]);
    // O_WRONLY | O_APPEND (0x8).
    let fd = open(&mut h, "made", 1 | 0x8);

    write_to(&mut h, fd, b"d");
    call(&mut h, "close", &[fd]);
    assert_eq!(h.fs.file_size("/tmp/made"), 4);
    // O_CREAT | O_EXCL (0x800) on an existing file.
    assert_eq!(open(&mut h, "made", 0x200 | 0x800 | 1), u64::MAX);
    assert_eq!(errno(&h), EEXIST as u32);
    // O_TRUNC is 0x400.
    let fd = open(&mut h, "made", 0x400 | 1);

    call(&mut h, "close", &[fd]);
    assert_eq!(h.fs.file_size("/tmp/made"), 0);
    // Darwin's ENOTEMPTY is 66.
    call(&mut h, "mkdir", &[cstring("full").as_ptr() as u64, 0o755]);
    open(&mut h, "full/x", 0x200 | 1);
    assert_eq!(
        call(&mut h, "rmdir", &[cstring("full").as_ptr() as u64]),
        u64::MAX
    );
    assert_eq!(errno(&h), 66);
}

#[test]
fn mkdtemp_fills_the_template_with_a_new_directory() {
    let mut h = host();
    let template = cstring("tmp-XXXXXX");
    let first = call(&mut h, "mkdtemp", &[template.as_ptr() as u64]);

    assert_eq!(first, template.as_ptr() as u64);
    let made = cstr(first);

    assert!(
        made.starts_with("tmp-") && !made.ends_with("XXXXXX"),
        "{made}"
    );
    assert!(h.fs.is_dir(&format!("/tmp/{made}")));
    // The next call finds the first name taken.
    let again = cstring("tmp-XXXXXX");

    call(&mut h, "mkdtemp", &[again.as_ptr() as u64]);
    assert_ne!(cstr(again.as_ptr() as u64), made);
    // A template without the six `X`s is refused.
    let bad = cstring("tmp-XXXXX");

    assert_eq!(call(&mut h, "mkdtemp", &[bad.as_ptr() as u64]), 0);
    assert_eq!(errno(&h), EINVAL as u32);
}

#[test]
fn stat_access_and_chmod_describe_files_and_directories() {
    let mut h = host();
    let fd = open(&mut h, "s.txt", O_CREAT | O_RDWR);

    write_to(&mut h, fd, b"12345");
    let file = cstring("s.txt");
    let (mode, size, links) = stat_of(&mut h, "stat", file.as_ptr() as u64).unwrap();

    assert_eq!((mode, size, links), (S_IFREG | 0o644, 5, 1));
    assert_eq!(stat_of(&mut h, "lstat", file.as_ptr() as u64).unwrap().1, 5);
    assert_eq!(stat_of(&mut h, "fstat", fd).unwrap().1, 5);
    let (mode, size, _) = stat_of(&mut h, "stat", cstring("/tmp").as_ptr() as u64).unwrap();

    assert_eq!((mode, size), (S_IFDIR | 0o755, 4096));
    assert_eq!(
        stat_of(&mut h, "stat", cstring("nope").as_ptr() as u64),
        Err(ENOENT as u32)
    );
    assert_eq!(stat_of(&mut h, "fstat", 99), Err(EBADF as u32));

    for symbol in ["access", "chmod"] {
        assert_eq!(call(&mut h, symbol, &[file.as_ptr() as u64, 0o600]), 0);
        let dir = cstring("/tmp");

        assert_eq!(call(&mut h, symbol, &[dir.as_ptr() as u64, 0]), 0);
        let missing = cstring("nope");

        assert_eq!(
            call(&mut h, symbol, &[missing.as_ptr() as u64, 0]),
            u64::MAX
        );
        assert_eq!(errno(&h), ENOENT as u32, "{symbol}");
    }

    assert_eq!(call(&mut h, "fchmod", &[fd, 0o600]), 0);
    assert_eq!(call(&mut h, "fchmod", &[fd + 40, 0o600]), u64::MAX);
    assert_eq!(errno(&h), EBADF as u32);
}

#[test]
fn unlink_remove_and_rename_move_files_and_keep_their_identity() {
    let mut h = host();
    let fd = open(&mut h, "old", O_CREAT | O_WRONLY);

    write_to(&mut h, fd, b"data");
    call(&mut h, "close", &[fd]);
    let (old, new) = (cstring("old"), cstring("new"));
    let before = h.fs.inode("/tmp/old");
    let stamp = h.fs.mtimes["/tmp/old"];

    let pair = [old.as_ptr() as u64, new.as_ptr() as u64];

    assert_eq!(call(&mut h, "rename", &pair), 0);
    assert_eq!(open(&mut h, "old", 0), u64::MAX);
    assert_eq!(errno(&h), ENOENT as u32);
    assert_eq!(h.fs.inode("/tmp/new"), before);
    assert_eq!(h.fs.mtimes["/tmp/new"], stamp);
    let moved = open(&mut h, "new", 0);

    assert_eq!(read_from(&mut h, moved, 8), b"data");
    // Renaming what is gone, or a directory, fails.
    assert_eq!(call(&mut h, "rename", &pair), u64::MAX);
    assert_eq!(errno(&h), ENOENT as u32);
    let tmp = cstring("/tmp");

    assert_eq!(
        call(
            &mut h,
            "rename",
            &[tmp.as_ptr() as u64, new.as_ptr() as u64]
        ),
        u64::MAX
    );
    assert_eq!(errno(&h), EINVAL as u32);

    assert_eq!(call(&mut h, "unlink", &[new.as_ptr() as u64]), 0);
    assert_eq!(call(&mut h, "unlink", &[new.as_ptr() as u64]), u64::MAX);
    assert_eq!(errno(&h), ENOENT as u32);

    // `remove` also takes empty directories; `unlink` leaves directories alone.
    h.fs.dirs.insert("/tmp/empty".to_string());
    let empty = cstring("/tmp/empty");

    assert_eq!(call(&mut h, "remove", &[empty.as_ptr() as u64]), 0);
    assert!(!h.fs.is_dir("/tmp/empty"));
    h.fs.dirs.insert("/tmp/again".to_string());
    let again = cstring("/tmp/again");

    assert_eq!(call(&mut h, "unlink", &[again.as_ptr() as u64]), u64::MAX);
    let nothing = cstring("nothing");

    assert_eq!(call(&mut h, "remove", &[nothing.as_ptr() as u64]), u64::MAX);
    assert_eq!(errno(&h), ENOENT as u32);
}

#[test]
fn hard_links_share_contents_and_count_in_stat() {
    let mut h = host();
    let fd = open(&mut h, "one", O_CREAT | O_RDWR);

    write_to(&mut h, fd, b"shared");
    let (one, two, gone) = (cstring("one"), cstring("two"), cstring("gone"));
    let link = [one.as_ptr() as u64, two.as_ptr() as u64];

    assert_eq!(call(&mut h, "link", &link), 0);
    assert_eq!(stat_of(&mut h, "stat", two.as_ptr() as u64).unwrap().2, 2);
    assert_eq!(h.fs.inode("/tmp/one"), h.fs.inode("/tmp/two"));
    // A write through one name shows in the other.
    write_to(&mut h, fd, b"+more");
    call(&mut h, "close", &[fd]);
    let via = open(&mut h, "two", 0);

    assert_eq!(read_from(&mut h, via, 32), b"shared+more");
    assert_eq!(call(&mut h, "link", &link), u64::MAX);
    assert_eq!(errno(&h), EEXIST as u32);
    let from_gone = [gone.as_ptr() as u64, two.as_ptr() as u64];

    assert_eq!(call(&mut h, "link", &from_gone), u64::MAX);
    assert_eq!(errno(&h), ENOENT as u32);
    // Dropping one name leaves the other with the contents and a single link.
    assert_eq!(call(&mut h, "unlink", &[one.as_ptr() as u64]), 0);
    assert_eq!(
        stat_of(&mut h, "stat", two.as_ptr() as u64).unwrap(),
        (S_IFREG | 0o644, 11, 1)
    );
}

#[test]
fn working_directory_follows_chdir_and_resolves_relative_paths() {
    let mut h = host();
    let mut buf = [0u8; 16];
    let at = buf.as_mut_ptr() as u64;

    assert_eq!(call(&mut h, "getcwd", &[at, 16]), at);
    assert_eq!(&buf[..5], b"/tmp\0");
    // The buffer must hold the path and its terminator.
    assert_eq!(call(&mut h, "getcwd", &[at, 4]), 0);
    assert_eq!(errno(&h), 34);

    let sub = cstring("sub");

    assert_eq!(call(&mut h, "mkdir", &[sub.as_ptr() as u64, 0o755]), 0);
    assert_eq!(call(&mut h, "chdir", &[sub.as_ptr() as u64]), 0);
    call(&mut h, "getcwd", &[at, 16]);
    assert_eq!(&buf[..9], b"/tmp/sub\0");
    assert_ne!(open(&mut h, "inside", O_CREAT | O_WRONLY), u64::MAX);
    assert!(h.fs.exists_file("/tmp/sub/inside"));
    // A file is no directory.
    let inside = cstring("inside");

    assert_eq!(call(&mut h, "chdir", &[inside.as_ptr() as u64]), u64::MAX);
    assert_eq!(errno(&h), ENOENT as u32);
    let up = cstring("..");

    assert_eq!(call(&mut h, "chdir", &[up.as_ptr() as u64]), 0);
    assert_eq!(h.cwd, "/tmp");

    h.cwd.clear();
    call(&mut h, "getcwd", &[at, 16]);
    assert_eq!(&buf[..2], b"/\0");
}

#[test]
fn realpath_fills_the_given_buffer_or_allocates_one() {
    let mut h = host();

    open(&mut h, "real.txt", O_CREAT | O_WRONLY);
    let name = cstring("./real.txt");
    let mut out = [0u8; 32];

    for symbol in ["realpath", "realpath$DARWIN_EXTSN"] {
        let args = [name.as_ptr() as u64, out.as_mut_ptr() as u64];

        assert_eq!(call(&mut h, symbol, &args), out.as_ptr() as u64, "{symbol}");
        assert_eq!(&out[..14], b"/tmp/real.txt\0", "{symbol}");
    }

    let fresh = call(&mut h, "realpath", &[name.as_ptr() as u64, 0]);

    assert_ne!(fresh, 0);
    assert_eq!(read_bytes(fresh, 14), b"/tmp/real.txt\0");
    let dir = cstring("/tmp");

    assert_ne!(call(&mut h, "realpath", &[dir.as_ptr() as u64, 0]), 0);
    let nothing = cstring("nothing");
    let missing = call(&mut h, "realpath", &[nothing.as_ptr() as u64, 0]);

    assert_eq!((missing, errno(&h)), (0, ENOENT as u32));
}

#[test]
fn mkdir_and_rmdir_enforce_the_directory_rules() {
    let mut h = host();
    let (a, ab, file) = (cstring("a"), cstring("a/b"), cstring("file"));

    assert_eq!(
        call(&mut h, "mkdir", &[ab.as_ptr() as u64, 0o755]),
        u64::MAX
    );
    assert_eq!(errno(&h), ENOENT as u32);
    assert_eq!(call(&mut h, "mkdir", &[a.as_ptr() as u64, 0o755]), 0);
    assert_eq!(call(&mut h, "mkdir", &[a.as_ptr() as u64, 0o755]), u64::MAX);
    assert_eq!(errno(&h), EEXIST as u32);
    open(&mut h, "file", O_CREAT | O_WRONLY);
    assert_eq!(call(&mut h, "mkdir", &[file.as_ptr() as u64, 0]), u64::MAX);
    assert_eq!(errno(&h), EEXIST as u32);

    assert_eq!(call(&mut h, "mkdir", &[ab.as_ptr() as u64, 0o755]), 0);
    assert_eq!(call(&mut h, "rmdir", &[a.as_ptr() as u64]), u64::MAX);
    assert_eq!(errno(&h), ENOTEMPTY as u32);
    assert_eq!(call(&mut h, "rmdir", &[file.as_ptr() as u64]), u64::MAX);
    assert_eq!(errno(&h), ENOTDIR as u32);
    let absent = cstring("zzz");

    assert_eq!(call(&mut h, "rmdir", &[absent.as_ptr() as u64]), u64::MAX);
    assert_eq!(errno(&h), ENOENT as u32);
    assert_eq!(call(&mut h, "rmdir", &[ab.as_ptr() as u64]), 0);
    assert_eq!(call(&mut h, "rmdir", &[a.as_ptr() as u64]), 0);
    assert!(!h.fs.is_dir("/tmp/a"));
    // The name can be made again after it was removed.
    assert_eq!(call(&mut h, "mkdir", &[a.as_ptr() as u64, 0o755]), 0);
}

#[test]
fn directory_streams_list_dot_entries_then_the_contents() {
    let mut h = host();
    let (d, inner) = (cstring("d"), cstring("d/inner"));

    call(&mut h, "mkdir", &[d.as_ptr() as u64, 0o755]);
    call(&mut h, "mkdir", &[inner.as_ptr() as u64, 0o755]);
    open(&mut h, "d/file.txt", O_CREAT | O_WRONLY);

    let stream = call(&mut h, "opendir", &[d.as_ptr() as u64]);

    assert_ne!(stream, 0);
    let mut seen = Vec::new();

    for symbol in ["readdir", "readdir64"].into_iter().cycle() {
        let entry = call(&mut h, symbol, &[stream]);

        if entry == 0 {
            break;
        }

        seen.push((cstr(entry + 19), read_u8(entry + 18)));
    }

    let expected = [(".", 4), ("..", 4), ("file.txt", 8), ("inner", 4)];

    assert_eq!(seen, expected.map(|(name, kind)| (name.to_string(), kind)));
    // The stream stays at its end until it is closed.
    assert_eq!(call(&mut h, "readdir", &[stream]), 0);
    assert_eq!(call(&mut h, "closedir", &[stream]), 0);
    assert_eq!(call(&mut h, "closedir", &[stream]), u64::MAX);
    assert_eq!(errno(&h), EBADF as u32);
    assert_eq!(call(&mut h, "readdir", &[stream]), 0);

    let file = cstring("d/file.txt");
    let opened = call(&mut h, "opendir", &[file.as_ptr() as u64]);

    assert_eq!((opened, errno(&h)), (0, ENOTDIR as u32));
    let nowhere = cstring("nowhere");
    let opened = call(&mut h, "opendir", &[nowhere.as_ptr() as u64]);

    assert_eq!((opened, errno(&h)), (0, ENOENT as u32));
}

fn stdin_stream(h: &mut SandboxHost) -> u64 {
    read_u64(h.foreign_data("stdin").unwrap())
}

#[test]
fn stdin_reads_lines_and_characters_until_the_end() {
    let mut h = host();

    h.set_stdin(b"first\nsecond\nthird line\nxyz");
    let stream = stdin_stream(&mut h);

    // `__stdinp` is the same stream, and other variables are not served.
    assert_eq!(read_u64(h.foreign_data("__stdinp").unwrap()), stream);
    assert_eq!(h.foreign_data("stdout"), None);

    let mut line = [0u8; 32];
    let at = line.as_mut_ptr() as u64;

    assert_eq!(call(&mut h, "fgets", &[at, 32, stream]), at);
    assert_eq!(&line[..7], b"first\n\0");
    // A short buffer takes part of a line.
    call(&mut h, "fgets", &[at, 4, stream]);
    assert_eq!(&line[..4], b"sec\0");
    assert_eq!(call(&mut h, "fgets", &[at, 1, stream]), 0);

    let (mut text, mut capacity) = (0u64, 0u64);
    let slots = [&raw mut text as u64, &raw mut capacity as u64];

    assert_eq!(call(&mut h, "getline", &[slots[0], slots[1], stream]), 4);
    assert_eq!(read_bytes(text, 5), b"ond\n\0");
    assert!(capacity >= 120);
    // The buffer is reused when it is big enough.
    let first_buffer = text;
    let n = call(
        &mut h,
        "getdelim",
        &[slots[0], slots[1], b' ' as u64, stream],
    );

    assert_eq!((n, text), (6, first_buffer));
    assert_eq!(read_bytes(text, 7), b"third \0");

    assert_eq!(call(&mut h, "getc", &[stream]), b'l' as u64);
    assert_eq!(call(&mut h, "ungetc", &[b'L' as u64, stream]), b'L' as u64);
    assert_eq!(call(&mut h, "fgetc", &[stream]), b'L' as u64);
    assert_eq!(call(&mut h, "getc_unlocked", &[stream]), b'i' as u64);
    assert_eq!(call(&mut h, "fgetc_unlocked", &[stream]), b'n' as u64);
    assert_eq!(call(&mut h, "getchar", &[]), b'e' as u64);
    assert_eq!(call(&mut h, "getchar_unlocked", &[]), b'\n' as u64);
    assert_eq!(call(&mut h, "ungetc", &[(-1i64) as u64, stream]), u64::MAX);
    assert_eq!(call(&mut h, "feof", &[stream]), 0);

    let mut rest = [0u8; 8];
    let into = rest.as_mut_ptr() as u64;

    assert_eq!(call(&mut h, "fread", &[into, 1, 8, stream]), 3);
    assert_eq!(&rest[..3], b"xyz");
    assert_eq!(call(&mut h, "feof", &[stream]), 1);
    assert_eq!(call(&mut h, "fread", &[into, 0, 8, stream]), 0);
    assert_eq!(call(&mut h, "fgetc", &[stream]), u64::MAX);
    assert_eq!(call(&mut h, "getchar", &[]), u64::MAX);
    assert_eq!(call(&mut h, "fgets", &[at, 32, stream]), 0);
    assert_eq!(
        call(&mut h, "getline", &[slots[0], slots[1], stream]),
        u64::MAX
    );
}

#[test]
fn stdin_getline_grows_a_small_buffer_and_read_takes_descriptor_zero() {
    let mut h = host();

    h.set_stdin(&[b'a'; 200]);
    h.feed_stdin(b"\nrest");
    let stream = stdin_stream(&mut h);
    let small = h.alloc(4);
    let (mut text, mut capacity) = (small, 4u64);
    let slots = [&raw mut text as u64, &raw mut capacity as u64];

    assert_eq!(call(&mut h, "getline", &[slots[0], slots[1], stream]), 201);
    assert_ne!(text, small);
    assert!(capacity >= 202);
    assert!(!h.allocations.contains_key(&small));
    assert_eq!(read_bytes(text + 200, 2), b"\n\0");

    let mut buf = [0u8; 16];
    let at = buf.as_mut_ptr() as u64;

    assert_eq!(call(&mut h, "read", &[0, at, 3]), 3);
    assert_eq!(&buf[..3], b"res");
    assert_eq!(call(&mut h, "read", &[0, at, 16]), 1);
    assert_eq!(call(&mut h, "read", &[0, at, 16]), 0);
    // A line call on a stream that is not standard input is left to others.
    assert!(h.stdin_foreign(LibcFn::Getline, &[0, 0, 0]).is_none());
}

#[test]
fn stdin_wants_data_only_while_a_read_would_find_too_little() {
    let mut h = host();
    let stream = stdin_stream(&mut h);
    let line = [0, 32, stream];

    assert!(h.stdin_wants_data("read", &[0, 0, 8]));
    assert!(!h.stdin_wants_data("read", &[0, 0, 0]));
    assert!(!h.stdin_wants_data("read", &[5, 0, 8]));
    assert!(h.stdin_wants_data("fread", &[0, 2, 4, stream]));
    assert!(!h.stdin_wants_data("fread", &[0, 0, 4, stream]));
    assert!(!h.stdin_wants_data("fread", &[0, 1, 4, stream + 8]));
    assert!(h.stdin_wants_data("fgets", &line));
    assert!(!h.stdin_wants_data("fgets", &[0, 1, stream]));
    assert!(h.stdin_wants_data("getline", &[0, 0, stream]));
    assert!(h.stdin_wants_data("getdelim", &[0, 0, b';' as u64, stream]));
    assert!(h.stdin_wants_data("fgetc", &[stream]));
    assert!(h.stdin_wants_data("getc_unlocked", &[stream]));
    assert!(h.stdin_wants_data("getchar", &[]));
    assert!(!h.stdin_wants_data("malloc", &[8]));
    assert!(!h.stdin_wants_data("no_such_function", &[]));

    // Enough buffered input, or a delimiter in it, satisfies the call.
    h.feed_stdin(b"ab;");
    assert!(!h.stdin_wants_data("read", &[0, 0, 8]));
    assert!(h.stdin_wants_data("fread", &[0, 1, 4, stream]));
    assert!(!h.stdin_wants_data("fread", &[0, 1, 3, stream]));
    assert!(h.stdin_wants_data("fgets", &line));
    assert!(!h.stdin_wants_data("getdelim", &[0, 0, b';' as u64, stream]));
    assert!(h.stdin_wants_data("getline", &[0, 0, stream]));
    h.feed_stdin(b"\n");
    assert!(!h.stdin_wants_data("fgets", &line));
    assert!(!h.stdin_wants_data("getline", &[0, 0, stream]));

    // Once the input is over, nothing waits.
    let mut ended = host();

    ended.end_stdin();
    assert!(!ended.stdin_wants_data("getchar", &[]));
    let mut closed = host();

    closed.close_stdin();
    assert!(!closed.stdin_wants_data("getchar", &[]));
}

#[test]
fn stdin_end_marker_is_consumed_by_the_read_that_finds_nothing() {
    let mut h = host();
    let stream = stdin_stream(&mut h);

    h.feed_stdin(b"x");
    h.end_stdin();
    assert_eq!(call(&mut h, "getc", &[stream]), b'x' as u64);
    assert_eq!(call(&mut h, "getc", &[stream]), u64::MAX);
    assert_eq!(call(&mut h, "feof", &[stream]), 1);
    // The end was reported once; later input can still arrive.
    assert!(h.stdin_wants_data("getchar", &[]));
    h.feed_stdin(b"y");
    assert_eq!(call(&mut h, "getchar", &[]), b'y' as u64);
    assert_eq!(call(&mut h, "feof", &[stream]), 0);
}

#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "the sandbox's records are read back from host memory"
)]
fn darwin_file_records_match_stat_and_dirent_layouts() {
    let mut h = host();

    // Darwin runs only on 64-bit CPUs, so its records are placed by a 64-bit layout on any host.
    let layout = crate::target::Target::new(
        crate::target::TargetOs::MacOS,
        crate::target::TargetCpu::Arm64,
    )
    .data_layout();

    super::guest::with_memory(
        crate::program_memory::ProgramMemory::for_tests(),
        crate::interp::addresses::AddressMap::HOST,
        layout,
        || {
            h.set_file_target(crate::target::TargetOs::MacOS);
            let root = cstring("/tmp");
            let mut st = [0xa5_u8; 160];

            assert_eq!(
                call(
                    &mut h,
                    "stat",
                    &[root.as_ptr() as u64, st.as_mut_ptr() as u64]
                ),
                0
            );
            assert_eq!(
                u16::from_le_bytes(st[4..6].try_into().unwrap()) & 0xf000,
                S_IFDIR as u16
            );
            assert_eq!(u16::from_le_bytes(st[6..8].try_into().unwrap()), 1);
            assert_eq!(u64::from_le_bytes(st[96..104].try_into().unwrap()), 4096);
            assert!(st[144..].iter().all(|&byte| byte == 0xa5));
            let stream = call(&mut h, "opendir", &[root.as_ptr() as u64]);

            assert_ne!(stream, 0);
            let entry = call(&mut h, "readdir", &[stream]);

            assert_eq!(read_u8(entry + 20), 4);
            assert_eq!(cstr(entry + 21), ".");
            assert_eq!(read_u8(entry + 18), 1);
            assert_eq!(call(&mut h, "closedir", &[stream]), 0);
            // Switching back preserves the sandbox's Linux/wasm layout.
            h.set_file_target(crate::target::TargetOs::Wasm);
            assert_eq!(
                stat_of(&mut h, "stat", root.as_ptr() as u64).unwrap().0 & 0xf000,
                S_IFDIR
            );
        },
    );
}

/// The i686 Linux `struct stat` (64-bit `time_t`): 108 bytes, 8-byte fields packed on 4.
#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "the sandbox's records are read back from host memory"
)]
fn i686_linux_stat_record_has_the_32_bit_layout() {
    let mut h = host();

    h.set_file_target(crate::target::TargetOs::Linux);
    h.set_cpu(crate::target::TargetCpu::X86);
    let root = cstring("/tmp");
    let mut st = [0xa5_u8; 120];
    let layout = crate::target::Target::new(
        crate::target::TargetOs::Linux,
        crate::target::TargetCpu::X86,
    )
    .data_layout();
    let result = super::guest::with_memory(
        crate::program_memory::ProgramMemory::for_tests(),
        crate::interp::addresses::AddressMap::HOST,
        layout,
        || {
            call(
                &mut h,
                "stat",
                &[root.as_ptr() as u64, st.as_mut_ptr() as u64],
            )
        },
    );

    assert_eq!(result, 0);
    let word = |at: usize| u32::from_le_bytes(st[at..at + 4].try_into().unwrap());

    assert_eq!(word(16) & 0xf000, S_IFDIR);
    assert_eq!(word(20), 1);
    assert_eq!(word(48), 4096);
    assert_eq!(word(60), BASE_MTIME as u32);
    assert_eq!(word(76), BASE_MTIME as u32);
    assert_eq!(word(92), BASE_MTIME as u32);
    assert!(st[108..].iter().all(|&byte| byte == 0xa5));
}

/// The s390x Linux `struct stat` is big-endian, with the times before the block counts.
#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "the sandbox's records are read back from host memory"
)]
fn s390x_linux_stat_record_is_big_endian() {
    let mut h = host();

    h.set_file_target(crate::target::TargetOs::Linux);
    h.set_cpu(crate::target::TargetCpu::S390x);
    let root = cstring("/tmp");
    let mut st = [0xa5_u8; 152];
    let layout = crate::target::Target::new(
        crate::target::TargetOs::Linux,
        crate::target::TargetCpu::S390x,
    )
    .data_layout();
    let result = super::guest::with_memory(
        crate::program_memory::ProgramMemory::for_tests(),
        crate::interp::addresses::AddressMap::HOST,
        layout,
        || {
            call(
                &mut h,
                "stat",
                &[root.as_ptr() as u64, st.as_mut_ptr() as u64],
            )
        },
    );

    assert_eq!(result, 0);
    let word = |at: usize| u32::from_be_bytes(st[at..at + 4].try_into().unwrap());
    let long = |at: usize| u64::from_be_bytes(st[at..at + 8].try_into().unwrap());

    assert_eq!(long(16), 1); // st_nlink
    assert_eq!(word(24) & 0xf000, S_IFDIR);
    assert_eq!(long(56), BASE_MTIME); // st_atim
    assert_eq!(long(104), 4096); // st_blksize
    assert!(st[144..].iter().all(|&byte| byte == 0xa5));
}

#[test]
fn a_host_folder_is_listed_by_its_full_name_and_from_inside_it() {
    // On Windows the full name starts with a drive (`D:/a/b`), which the sandbox's own paths
    // (`/D:/a/b`) must resolve to the same folder.
    // Not test_support::TempDir: a test in jaic's own src/ must not link test_support (see its docs).
    let dir = std::env::temp_dir().join(format!("jaic-sandbox-host-folder-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.jai"), "x").unwrap();
    let cwd = std::fs::canonicalize(&dir)
        .unwrap()
        .to_string_lossy()
        .into_owned();

    super::guest::use_host_memory();
    let mut h = SandboxHost::with_files(Arc::new(crate::sema::NativeFs), &cwd);
    let names = |h: &mut SandboxHost, path: &str| {
        let path = cstring(path);
        let stream = call(h, "opendir", &[path.as_ptr() as u64]);

        assert_ne!(stream, 0, "{}", String::from_utf8_lossy(&path));
        let mut seen = Vec::new();

        loop {
            let entry = call(h, "readdir", &[stream]);

            if entry == 0 {
                break;
            }

            seen.push(cstr(entry + 19));
        }

        call(h, "closedir", &[stream]);
        seen
    };
    let full = crate::paths::to_slash(&cwd);

    for path in [full.clone(), format!("{full}/."), ".".to_string()] {
        assert!(
            names(&mut h, &path).contains(&"a.jai".to_string()),
            "{path}"
        );
    }

    let file = cstring(&format!("{full}/a.jai"));

    assert_eq!(call(&mut h, "access", &[file.as_ptr() as u64, 0]), 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Drive and share paths map to sandbox paths and back, in their plain and `\\?\` forms.
#[test]
fn windows_drive_and_share_paths_have_sandbox_names() {
    for (windows, sandbox, back) in [
        (r"C:\a\b", "/C:/a/b", "C:/a/b"),
        (r"\\?\D:\x", "/D:/x", "D:/x"),
        (
            r"\\server\share\dir",
            "/UNC/server/share/dir",
            r"\\server\share\dir",
        ),
        (
            r"\\?\UNC\server\share",
            "/UNC/server/share",
            r"\\server\share",
        ),
    ] {
        assert_eq!(from_windows(windows).as_deref(), Some(sandbox), "{windows}");
        assert_eq!(to_windows(sandbox).as_deref(), Some(back), "{sandbox}");
    }

    assert_eq!(
        from_windows("//server/share/x").as_deref(),
        Some("/UNC/server/share/x")
    );

    // Device paths get a name of their own that no file has.
    for (device, name) in [
        (r"\\.\pipe\x", "/DEVICE/pipe/x"),
        (r"\\?\Volume{0a}\x", "/DEVICE/Volume{0a}/x"),
    ] {
        assert_eq!(from_windows(device).as_deref(), Some(name), "{device}");
        assert_eq!(to_windows(name), None, "{name}");
    }

    assert_eq!(from_windows("relative\\name"), None);
    assert_eq!(to_windows("/tmp/x"), None);
}

/// A Windows host's share directory is the sandbox's working directory, and relative paths
/// resolve inside it.
#[cfg(windows)]
#[test]
fn a_share_working_directory_resolves_relative_paths() {
    let cwd = absolute("/", r"\\server\share\project");

    assert_eq!(cwd, "/UNC/server/share/project");
    assert_eq!(
        absolute(&cwd, "src/main.jai"),
        "/UNC/server/share/project/src/main.jai"
    );
    // `..` stops at the share, the drive and the device it starts from.
    assert_eq!(absolute(&cwd, "../../../x"), "/UNC/server/share/x");
    assert_eq!(absolute("/", r"\\srv\share\..\x"), "/UNC/srv/share/x");
    assert_eq!(absolute("/", r"C:\..\x"), "/C:/x");
    assert_eq!(absolute(&cwd, r"\\.\pipe\..\..\x"), "/DEVICE/pipe/x");
    assert_eq!(
        host_path("/UNC/server/share/project/src").as_ref(),
        Path::new(r"\\server\share\project\src")
    );
}

#[test]
fn chmod_changes_the_permission_bits_that_stat_reports() {
    let mut h = host();
    let (file, copy, folder) = (cstring("f"), cstring("g"), cstring("d"));
    let fd = open(&mut h, "f", O_CREAT | O_WRONLY);

    call(&mut h, "close", &[fd]);
    assert_eq!(
        stat_of(&mut h, "stat", file.as_ptr() as u64).unwrap().0,
        0o100_644
    );
    assert_eq!(call(&mut h, "chmod", &[file.as_ptr() as u64, 0o600]), 0);
    assert_eq!(
        stat_of(&mut h, "stat", file.as_ptr() as u64).unwrap().0,
        0o100_600
    );

    // The bits stay with the file when it is renamed, and go when it is removed.
    assert_eq!(
        call(
            &mut h,
            "rename",
            &[file.as_ptr() as u64, copy.as_ptr() as u64]
        ),
        0
    );
    assert_eq!(
        stat_of(&mut h, "stat", copy.as_ptr() as u64).unwrap().0,
        0o100_600
    );
    assert_eq!(call(&mut h, "unlink", &[copy.as_ptr() as u64]), 0);
    let fd = open(&mut h, "g", O_CREAT | O_WRONLY);

    call(&mut h, "close", &[fd]);
    assert_eq!(
        stat_of(&mut h, "stat", copy.as_ptr() as u64).unwrap().0,
        0o100_644
    );

    // A folder keeps them too, and the type bits are not changeable.
    assert_eq!(call(&mut h, "mkdir", &[folder.as_ptr() as u64, 0o755]), 0);
    assert_eq!(call(&mut h, "chmod", &[folder.as_ptr() as u64, 0o700]), 0);
    assert_eq!(
        stat_of(&mut h, "stat", folder.as_ptr() as u64).unwrap().0,
        0o040_700
    );
    assert_eq!(
        call(
            &mut h,
            "chmod",
            &[cstring("missing").as_ptr() as u64, 0o600]
        ),
        u64::MAX
    );
    assert_eq!(errno(&h), ENOENT as u32);
}

#[test]
fn utimensat_sets_the_modification_time_that_stat_reports() {
    let mut h = host();
    let file = cstring("t");
    let fd = open(&mut h, "t", O_CREAT | O_WRONLY);

    call(&mut h, "close", &[fd]);
    // struct timespec times[2]: the access time is not kept, the modification time is.
    let mut times = [0u64; 4];

    times[2] = 1_500_000_000;
    times[3] = 123_456_789;
    let at_cwd = (-100i64) as u64;

    assert_eq!(
        call(
            &mut h,
            "utimensat",
            &[at_cwd, file.as_ptr() as u64, times.as_ptr() as u64, 0]
        ),
        0
    );
    assert_eq!(mtime_of(&mut h, "t"), (1_500_000_000, 123_456_789));

    // UTIME_OMIT leaves it alone; writing moves it on and clears the fraction.
    times[3] = 0x3fff_fffe;
    assert_eq!(
        call(
            &mut h,
            "utimensat",
            &[at_cwd, file.as_ptr() as u64, times.as_ptr() as u64, 0]
        ),
        0
    );
    assert_eq!(mtime_of(&mut h, "t"), (1_500_000_000, 123_456_789));
    let fd = open(&mut h, "t", O_WRONLY);

    write_to(&mut h, fd, b"x");
    call(&mut h, "close", &[fd]);
    let (seconds, nanos) = mtime_of(&mut h, "t");

    assert_ne!(seconds, 1_500_000_000);
    assert_eq!(nanos, 0);

    // A missing path fails.
    let none = cstring("none");

    assert_eq!(
        call(
            &mut h,
            "utimensat",
            &[at_cwd, none.as_ptr() as u64, times.as_ptr() as u64, 0]
        ),
        u64::MAX
    );
    assert_eq!(errno(&h), ENOENT as u32);
}

#[test]
fn symbolic_links_are_followed_by_paths_and_reported_by_lstat_and_readlink() {
    let mut h = host();
    let (target, link, folder, via) = (
        cstring("target.txt"),
        cstring("l"),
        cstring("d"),
        cstring("dl"),
    );
    let ptr = |c: &Vec<u8>| c.as_ptr() as u64;

    // A link may point at nothing yet: stat follows it and fails, lstat sees the link.
    assert_eq!(call(&mut h, "symlink", &[ptr(&target), ptr(&link)]), 0);
    assert_eq!(
        call(&mut h, "symlink", &[ptr(&target), ptr(&link)]),
        u64::MAX
    );
    assert_eq!(errno(&h), EEXIST as u32);
    assert_eq!(stat_of(&mut h, "stat", ptr(&link)), Err(ENOENT as u32));
    let (mode, size, _) = stat_of(&mut h, "lstat", ptr(&link)).unwrap();

    assert_eq!(mode & 0o170_000, 0o120_000);
    assert_eq!(size, 10);

    // Once the target exists the link reads through to it.
    let fd = open(&mut h, "target.txt", O_CREAT | O_WRONLY);

    write_to(&mut h, fd, b"hi");
    call(&mut h, "close", &[fd]);
    assert_eq!(stat_of(&mut h, "stat", ptr(&link)).unwrap().1, 2);
    let fd = open(&mut h, "l", 0);

    assert_eq!(read_from(&mut h, fd, 2), b"hi");

    // readlink gives the text, cut to the buffer and with no terminator.
    let mut buffer = [0u8; 4];

    assert_eq!(
        call(
            &mut h,
            "readlink",
            &[ptr(&link), buffer.as_mut_ptr() as u64, 4]
        ),
        4
    );
    assert_eq!(&buffer, b"targ");
    assert_eq!(
        call(
            &mut h,
            "readlink",
            &[ptr(&target), buffer.as_mut_ptr() as u64, 4]
        ),
        u64::MAX
    );
    assert_eq!(errno(&h), EINVAL as u32);
    assert_eq!(
        call(
            &mut h,
            "readlink",
            &[ptr(&cstring("none")), buffer.as_mut_ptr() as u64, 4]
        ),
        u64::MAX
    );
    assert_eq!(errno(&h), ENOENT as u32);

    // A link to a folder is entered by the paths below it, and is listed by name.
    assert_eq!(call(&mut h, "mkdir", &[ptr(&folder), 0o755]), 0);
    let fd = open(&mut h, "d/x", O_CREAT | O_WRONLY);

    write_to(&mut h, fd, b"in");
    call(&mut h, "close", &[fd]);
    assert_eq!(call(&mut h, "symlink", &[ptr(&folder), ptr(&via)]), 0);
    let fd = open(&mut h, "dl/x", 0);

    assert_eq!(read_from(&mut h, fd, 2), b"in");
    assert!(h.fs.list("/tmp").iter().any(|(name, _)| name == "dl"));

    // Removing the link leaves what it pointed at.
    assert_eq!(call(&mut h, "unlink", &[ptr(&link)]), 0);
    assert_eq!(stat_of(&mut h, "lstat", ptr(&link)), Err(ENOENT as u32));
    assert_eq!(stat_of(&mut h, "stat", ptr(&target)).unwrap().1, 2);

    // Links that point at each other are a loop.
    let (a, b) = (cstring("a"), cstring("b"));

    assert_eq!(call(&mut h, "symlink", &[ptr(&b), ptr(&a)]), 0);
    assert_eq!(call(&mut h, "symlink", &[ptr(&a), ptr(&b)]), 0);
    assert_eq!(stat_of(&mut h, "stat", ptr(&a)), Err(40));
}
