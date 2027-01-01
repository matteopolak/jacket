//! What `stat` reports besides the content: permission bits and times set by `chmod` and `utimensat`, the locks
//! descriptors of one file hold against each other, and the volume's sizes.
use super::*;
use crate::interp::errno::Errno;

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
    assert_eq!(errno(&h), Errno::NOENT.0);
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
    assert_eq!(errno(&h), Errno::NOENT.0);
}

const LOCK_SH: u64 = 1;
const LOCK_EX: u64 = 2;
const LOCK_NB: u64 = 4;
const LOCK_UN: u64 = 8;
const EAGAIN: u32 = 11;

#[test]
fn flock_orders_descriptors_that_open_the_same_file() {
    let mut h = host();
    let first = open(&mut h, "f", O_CREAT | O_RDWR);
    let second = open(&mut h, "f", O_RDWR);
    let other = open(&mut h, "g", O_CREAT | O_RDWR);

    // A free file can be locked; a second descriptor cannot lock it, shared or not, without waiting.
    assert_eq!(call(&mut h, "flock", &[first, LOCK_EX | LOCK_NB]), 0);
    assert_eq!(
        call(&mut h, "flock", &[second, LOCK_EX | LOCK_NB]),
        u64::MAX
    );
    assert_eq!(errno(&h), EAGAIN);
    assert_eq!(
        call(&mut h, "flock", &[second, LOCK_SH | LOCK_NB]),
        u64::MAX
    );

    // Another file is not affected.
    assert_eq!(call(&mut h, "flock", &[other, LOCK_EX | LOCK_NB]), 0);

    // Unlocking, or closing the descriptor, lets the other one in.
    assert_eq!(call(&mut h, "flock", &[first, LOCK_UN]), 0);
    assert_eq!(call(&mut h, "flock", &[second, LOCK_SH | LOCK_NB]), 0);
    assert_eq!(call(&mut h, "flock", &[first, LOCK_SH | LOCK_NB]), 0);
    assert_eq!(call(&mut h, "flock", &[first, LOCK_EX | LOCK_NB]), u64::MAX);
    call(&mut h, "close", &[second]);
    assert_eq!(call(&mut h, "flock", &[first, LOCK_EX | LOCK_NB]), 0);

    // A descriptor that is not open has no lock, and waiting for a lock nobody will release fails instead of hanging.
    assert_eq!(call(&mut h, "flock", &[first + 40, LOCK_EX]), u64::MAX);
    assert_eq!(errno(&h), Errno::BADF.0);
    let third = open(&mut h, "f", O_RDWR);

    assert_eq!(call(&mut h, "flock", &[third, LOCK_EX]), u64::MAX);
    assert_eq!(errno(&h), EAGAIN);
}

#[allow(
    clippy::disallowed_methods,
    reason = "the sandbox's records are read back from host memory"
)]
/// The counts `statvfs` wrote, as (block size, fragment size, blocks, free, available).
fn volume_of(h: &mut SandboxHost, symbol: &str, subject: u64) -> Option<(u64, u64, u64, u64, u64)> {
    let mut out = [0u8; 112];

    if call(h, symbol, &[subject, out.as_mut_ptr() as u64]) == u64::MAX {
        return None;
    }

    let word = |at: usize| u64::from_le_bytes(out[at..at + 8].try_into().unwrap());

    Some((word(0), word(8), word(16), word(24), word(32)))
}

#[test]
fn statvfs_describes_one_volume_for_every_path() {
    let mut h = host();
    let fd = open(&mut h, "f", O_CREAT | O_WRONLY);
    let folder = cstring("/tmp");
    let file = cstring("f");

    let whole = volume_of(&mut h, "statvfs", folder.as_ptr() as u64).unwrap();

    assert!(whole.0 > 0 && whole.1 > 0, "block and fragment sizes");
    assert!(whole.2 > 0 && whole.4 <= whole.3 && whole.3 <= whole.2);
    assert_eq!(
        volume_of(&mut h, "statvfs", file.as_ptr() as u64),
        Some(whole)
    );
    assert_eq!(volume_of(&mut h, "fstatvfs", fd), Some(whole));
    assert_eq!(
        volume_of(&mut h, "statvfs64", file.as_ptr() as u64),
        Some(whole)
    );

    // A missing path and a descriptor that is not open fail with the errors `stat` gives.
    assert_eq!(
        volume_of(&mut h, "statvfs", cstring("missing").as_ptr() as u64),
        None
    );
    assert_eq!(errno(&h), Errno::NOENT.0);
    assert_eq!(volume_of(&mut h, "fstatvfs", fd + 40), None);
    assert_eq!(errno(&h), Errno::BADF.0);
}

#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "the sandbox's records are read back from host memory"
)]
fn statvfs_follows_the_programs_posix_layout() {
    // Darwin counts blocks in 32 bits after two 64-bit sizes; 32-bit Linux has 32-bit sizes before 64-bit counts.
    let mut darwin = host();

    darwin.darwin_files = true;
    let mut out = [0u8; 112];

    assert_eq!(
        call(
            &mut darwin,
            "statvfs",
            &[cstring("/tmp").as_ptr() as u64, out.as_mut_ptr() as u64]
        ),
        0
    );
    let word = |at: usize| u32::from_le_bytes(out[at..at + 4].try_into().unwrap());

    assert!(
        word(16) > 0 && word(24) <= word(20) && word(20) <= word(16),
        "u32 counts at 16, 20, 24"
    );

    let mut linux = host();

    linux.cpu = Some(crate::target::TargetCpu::X86);
    let mut out = [0u8; 112];

    assert_eq!(
        call(
            &mut linux,
            "statvfs",
            &[cstring("/tmp").as_ptr() as u64, out.as_mut_ptr() as u64]
        ),
        0
    );
    let (small, big) = (
        |at: usize| u32::from_le_bytes(out[at..at + 4].try_into().unwrap()),
        |at: usize| u64::from_le_bytes(out[at..at + 8].try_into().unwrap()),
    );

    assert!(small(0) > 0 && small(4) > 0, "32-bit sizes first");
    assert!(
        big(8) > 0 && big(24) <= big(16) && big(16) <= big(8),
        "64-bit counts at 8, 16, 24"
    );
}
