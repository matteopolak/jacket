//! The folder calls: making one and working in it.
use super::*;
use crate::interp::errno::Errno;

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
    assert!(h.files.fs.is_dir(&format!("/tmp/{made}")));
    // The next call finds the first name taken.
    let again = cstring("tmp-XXXXXX");

    call(&mut h, "mkdtemp", &[again.as_ptr() as u64]);
    assert_ne!(cstr(again.as_ptr() as u64), made);
    // A template without the six `X`s is refused.
    let bad = cstring("tmp-XXXXX");

    assert_eq!(call(&mut h, "mkdtemp", &[bad.as_ptr() as u64]), 0);
    assert_eq!(errno(&h), Errno::INVAL.0);
    // No directory is made under a file.
    open(&mut h, "plain", O_CREAT | O_WRONLY);
    let under = cstring("plain/XXXXXX");

    assert_eq!(call(&mut h, "mkdtemp", &[under.as_ptr() as u64]), 0);
    assert_eq!(errno(&h), Errno::NOTDIR.0);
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
    assert!(h.files.fs.exists_file("/tmp/sub/inside"));
    // A file is no directory.
    let inside = cstring("inside");

    assert_eq!(call(&mut h, "chdir", &[inside.as_ptr() as u64]), u64::MAX);
    assert_eq!(errno(&h), Errno::NOTDIR.0);
    let missing = cstring("missing");

    assert_eq!(call(&mut h, "chdir", &[missing.as_ptr() as u64]), u64::MAX);
    assert_eq!(errno(&h), Errno::NOENT.0);
    let up = cstring("..");

    assert_eq!(call(&mut h, "chdir", &[up.as_ptr() as u64]), 0);
    assert_eq!(h.files.cwd, "/tmp");

    h.files.cwd.clear();
    call(&mut h, "getcwd", &[at, 16]);
    assert_eq!(&buf[..2], b"/\0");
}

#[test]
fn openat_and_fstatat_resolve_against_the_working_directory() {
    let mut h = host();
    // `AT_FDCWD` is -100 on Linux.
    let here = -100i64 as u64;
    let name = cstring("made");
    let path = name.as_ptr() as u64;
    let fd = call(&mut h, "openat", &[here, path, O_CREAT | O_RDWR, 0o644]);

    assert_eq!(write_to(&mut h, fd, b"abc"), 3);

    let mut record = [0u8; 256];
    let out = record.as_mut_ptr() as u64;

    assert_eq!(call(&mut h, "fstatat", &[here, path, out, 0]), 0);
    // No folder is open, so nothing is relative to one.
    let refused = foreign(&mut h, "openat", &[fd, path, 0, 0]);

    assert!(refused.is_none());
}

#[test]
fn strerror_reads_the_number_as_the_programs_system_does() {
    let mut darwin = host();

    darwin.set_file_target(crate::target::TargetOs::MacOS);
    let text = call(&mut darwin, "strerror", &[66]);

    assert_eq!(read_bytes(text, 20), b"Directory not empty\0");
}
