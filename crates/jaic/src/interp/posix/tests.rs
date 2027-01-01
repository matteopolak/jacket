//! The ABI tables against the stdlib's generated POSIX declarations, which the compiler
//! evaluates for each target.
use std::fmt::Write;
use std::sync::Arc;

use super::{ERRORS, Open, PosixAbi, SYSCONF, StatSyscall};
#[cfg(unix)]
use crate::interp::clock::ClockKind;
use crate::interp::errno::Errno;
use crate::sema::{Compiler, NativeFs, Options, ProgramSource};
use crate::target::{TargetCpu, TargetOs};

/// Every POSIX target the stdlib declares, with the ABI the tables give it.
fn targets() -> Vec<(TargetOs, TargetCpu)> {
    let mut targets = vec![
        (TargetOs::MacOS, TargetCpu::X64),
        (TargetOs::MacOS, TargetCpu::Arm64),
    ];

    for cpu in [
        TargetCpu::X64,
        TargetCpu::Arm64,
        TargetCpu::X86,
        TargetCpu::Arm,
        TargetCpu::S390x,
        TargetCpu::PowerPc64,
    ] {
        targets.push((TargetOs::Linux, cpu));
    }

    for cpu in [TargetCpu::X64, TargetCpu::Arm64] {
        targets.push((TargetOs::Android, cpu));
    }

    targets
}

/// `#assert`s that the declarations of `os` on `cpu` agree with the tables.
fn assertions(abi: PosixAbi) -> String {
    let mut text = String::from("#import \"POSIX\";\n");
    let mut check = |name: &str, value: i64| {
        writeln!(text, "#assert {name} == {value} \"{name}\";").unwrap();
    };

    for &(name, linux, _) in ERRORS {
        check(name, i64::from(abi.errno(Errno(linux as u32)).0));
    }

    for (index, &(name, ..)) in SYSCONF.iter().enumerate() {
        check(&format!("_SC_{name}"), abi.sysconf_name(index) as i64);
    }

    // Read access is no bit (`O_RDONLY` is 0), so each flag is checked with it.
    let read = Open {
        read: true,
        ..Open::default()
    };
    let flags = [
        (
            "O_WRONLY",
            Open {
                write: true,
                ..Open::default()
            },
        ),
        (
            "O_RDWR",
            Open {
                write: true,
                ..read
            },
        ),
        (
            "O_CREAT",
            Open {
                create: true,
                ..read
            },
        ),
        (
            "O_EXCL",
            Open {
                exclusive: true,
                ..read
            },
        ),
        (
            "O_TRUNC",
            Open {
                truncate: true,
                ..read
            },
        ),
        (
            "O_APPEND",
            Open {
                append: true,
                ..read
            },
        ),
        (
            "O_NONBLOCK",
            Open {
                nonblock: true,
                ..read
            },
        ),
        (
            "O_DIRECTORY",
            Open {
                directory: true,
                ..read
            },
        ),
        (
            "O_NOFOLLOW",
            Open {
                no_follow: true,
                ..read
            },
        ),
        (
            "O_CLOEXEC",
            Open {
                close_on_exec: true,
                ..read
            },
        ),
        (
            "O_NOCTTY",
            Open {
                no_tty: true,
                ..read
            },
        ),
        (
            "O_SYNC",
            Open {
                sync: true,
                ..read
            },
        ),
    ];

    for (name, open) in flags {
        check(name, abi.encode_open(open) as i64);
        assert_eq!(
            abi.decode_open(abi.encode_open(open)),
            (open, 0),
            "{abi:?} {name}"
        );
    }

    #[cfg(unix)]
    {
        let pick = |linux: u64, darwin: u64| {
            if abi.darwin {
                darwin
            } else {
                linux
            }
        };
        let tables = [
            super::signals::SIGNALS,
            super::signals::MASK_HOW,
            super::process::COMMANDS,
        ];

        for &(name, linux, darwin) in tables.into_iter().flatten() {
            check(name, pick(linux, darwin) as i64);
        }

        for &(clock, linux, darwin) in super::CLOCKS {
            if let Some(number) = if abi.darwin {
                darwin
            } else {
                linux
            } {
                check(
                    &format!("cast(s64) {}", clock_name(clock)),
                    i64::from(number),
                );
            }
        }
    }

    check("AT_FDCWD", abi.at_working_directory());
    check("AT_SYMLINK_NOFOLLOW", abi.at_no_follow() as i64);

    if !abi.darwin && matches!(abi.cpu, TargetCpu::X64 | TargetCpu::Arm64) {
        for number in 0..500 {
            let name = match abi.stat_syscall(number) {
                Some(StatSyscall::Stat) => "SYS_stat",
                Some(StatSyscall::Lstat) => "SYS_lstat",
                Some(StatSyscall::Fstat) => "SYS_fstat",
                Some(StatSyscall::Fstatat) => "SYS_newfstatat",
                None => continue,
            };

            check(name, number as i64);
        }
    }

    text.push_str("main :: () {}\n");
    text
}

/// The constant the C libraries declare for `clock`.
#[cfg(unix)]
fn clock_name(clock: ClockKind) -> &'static str {
    match clock {
        ClockKind::Realtime => "CLOCK_REALTIME",
        ClockKind::RealtimeCoarse => "CLOCK_REALTIME_COARSE",
        ClockKind::Monotonic => "CLOCK_MONOTONIC",
        ClockKind::MonotonicCoarse => "CLOCK_MONOTONIC_COARSE",
        ClockKind::MonotonicRaw => "CLOCK_MONOTONIC_RAW",
        ClockKind::MonotonicRawApprox => "CLOCK_MONOTONIC_RAW_APPROX",
        ClockKind::Boottime => "CLOCK_BOOTTIME",
        ClockKind::UptimeRaw => "CLOCK_UPTIME_RAW",
        ClockKind::UptimeRawApprox => "CLOCK_UPTIME_RAW_APPROX",
        ClockKind::ProcessCpu => "CLOCK_PROCESS_CPUTIME_ID",
        ClockKind::ThreadCpu => "CLOCK_THREAD_CPUTIME_ID",
    }
}

#[test]
fn the_tables_agree_with_the_stdlib_declarations() {
    let stdlib = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib");

    for (os, cpu) in targets() {
        let abi = PosixAbi::of(os, cpu).expect("a POSIX target");
        let mut options = Options::host();

        crate::target::select_os_cpu(&mut options, Some(os), Some(cpu));
        options.import_paths = vec![stdlib.clone()];
        options.set_stdlib(&NativeFs, &stdlib);
        let mut compiler = Compiler::new(options, Arc::new(NativeFs));
        let source = assertions(abi);

        if let Err(error) = compiler.compile_sources(&[ProgramSource::String(source)]) {
            panic!("{os:?} {cpu:?}: {}", error.render(&compiler.src.sources));
        }
    }
}

#[test]
fn errors_one_os_lacks_become_eio_and_the_rest_round_trip() {
    let darwin = PosixAbi::new(true, None);

    for &(name, linux, number) in ERRORS {
        assert_eq!(
            u64::from(darwin.errno(Errno(linux as u32)).0),
            number,
            "{name}"
        );
        assert_eq!(
            u64::from(darwin.neutral_errno(number as u32).0),
            linux,
            "{name}"
        );
    }

    // Linux's EHWPOISON and Darwin's EAUTH have no counterpart.
    assert_eq!(darwin.errno(Errno(133)).0, 5);
    assert_eq!(darwin.neutral_errno(80).0, 5);
}

#[test]
fn open_flags_no_open_names_are_left_over() {
    let linux = PosixAbi::new(false, Some(TargetCpu::X64));
    // O_CREAT | O_WRONLY | O_LARGEFILE (none on x86-64) | O_PATH.
    let (open, rest) = linux.decode_open(0x40 | 1 | 0x0020_0000);

    assert!(open.create && open.write && !open.read);
    assert_eq!(rest, 0x0020_0000);
    // A 32-bit `open64` sets O_LARGEFILE, which needs nothing on the host.
    let i686 = PosixAbi::new(false, Some(TargetCpu::X86));

    assert_eq!(i686.decode_open(0x8000 | 2).1, 0);
}

#[test]
fn sysconf_settings_translate_between_the_two_libraries() {
    let linux = PosixAbi::new(false, None);
    let darwin = PosixAbi::new(true, None);

    for (index, &(name, number, other, _)) in SYSCONF.iter().enumerate() {
        assert_eq!(linux.sysconf_setting(number as i32), Some(index), "{name}");
        assert_eq!(darwin.sysconf_setting(other as i32), Some(index), "{name}");
        assert_eq!(darwin.sysconf_name(index), other, "{name}");
    }

    // 85 is Linux's `_SC_PHYS_PAGES`; macOS numbers another setting there.
    assert_eq!(darwin.sysconf_setting(85), None);
    assert_eq!(linux.sysconf_setting(-1), None);
}

#[cfg(unix)]
#[test]
fn mapping_flags_and_advice_are_translated() {
    use super::memory::{advice, map_flags, sync_flags};

    let linux = PosixAbi::new(false, None);
    let darwin = PosixAbi::new(true, None);

    // MAP_PRIVATE | MAP_ANONYMOUS | MAP_NORESERVE | MAP_STACK
    assert_eq!(map_flags(linux, darwin, 0x24022), Some(0x1042));
    assert_eq!(map_flags(darwin, linux, 0x1042), Some(0x4022));
    assert_eq!(map_flags(linux, linux, 0x22), Some(0x22));
    // MAP_HUGETLB and MAP_JIT have no counterpart.
    assert_eq!(map_flags(linux, darwin, 0x40022), None);
    assert_eq!(map_flags(darwin, linux, 0x1802), None);
    assert_eq!(sync_flags(linux, darwin, 4), Some(0x10));
    assert_eq!(sync_flags(darwin, linux, 0x11), Some(5));
    assert_eq!(advice(linux, darwin, 8), Some(5));
    assert_eq!(advice(linux, darwin, 4), None);
}
