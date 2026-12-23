use super::*;

#[test]
fn android_is_an_os_of_the_64_bit_cpus() {
    assert_eq!(parse_os("android"), Some(TargetOs::Android));
    assert_eq!(os_member(TargetOs::Android), "ANDROID");
    assert!(OS_NAMES.contains(&"android"));

    for (triple, cpu) in [
        ("aarch64-linux-android24", TargetCpu::Arm64),
        ("x86_64-linux-android", TargetCpu::X64),
    ] {
        let target = Target::parse(triple).unwrap();

        assert_eq!((target.os, target.cpu), (TargetOs::Android, cpu));
        assert_eq!(target.data_layout().pointer_size, 8);
        assert_eq!(target.data_layout().c.long, 8);
    }

    assert!(Target::parse("armv7-linux-androideabi").is_err());
    assert!(
        Target::parse("aarch64-linux-android21")
            .unwrap_err()
            .contains("API level 24")
    );
    assert_eq!(
        Target::parse("x86_64-linux-android").unwrap().to_string(),
        "x86_64-unknown-linux-android24"
    );

    let mut options = Options::host();

    select_os_cpu(
        &mut options,
        Some(TargetOs::Android),
        Some(TargetCpu::Arm64),
    );
    assert_eq!(
        (options.os(), options.cpu()),
        (TargetOs::Android, TargetCpu::Arm64)
    );
}

#[test]
fn ios_is_an_os_with_a_device_and_a_simulator() {
    assert_eq!(parse_os("ios"), Some(TargetOs::IOS));
    assert_eq!(os_member(TargetOs::IOS), "IOS");
    assert!(OS_NAMES.contains(&"ios"));

    let device = Target::parse("arm64-apple-ios").unwrap();

    assert_eq!((device.os, device.cpu), (TargetOs::IOS, TargetCpu::Arm64));
    assert!(device.is_apple() && device.is_ios() && !device.is_ios_simulator());
    assert!(!device.is_macos());
    assert_eq!(device.to_string(), "aarch64-apple-ios16.0");

    for (triple, cpu) in [
        ("arm64-apple-ios-simulator", TargetCpu::Arm64),
        ("aarch64-apple-ios16.0-sim", TargetCpu::Arm64),
        ("x86_64-apple-ios-simulator", TargetCpu::X64),
    ] {
        let target = Target::parse(triple).unwrap();

        assert_eq!((target.os, target.cpu), (TargetOs::IOS, cpu));
        assert!(target.is_ios_simulator(), "{triple}");
        assert_eq!(target.data_layout().pointer_size, 8);
        assert_eq!(target.data_layout().c.long, 8);
        assert_eq!(Target::parse(&target.to_string()).unwrap(), target);
    }

    assert_eq!(
        Target::ios_simulator(TargetCpu::X64).to_string(),
        "x86_64-apple-ios16.0-simulator"
    );
    // A device is arm64, and the version is the one jaic builds for.
    assert!(
        Target::parse("x86_64-apple-ios")
            .unwrap_err()
            .contains("iOS devices are arm64")
    );
    assert!(
        Target::parse("arm64-apple-ios12.0")
            .unwrap_err()
            .contains("iOS 16.0")
    );
    // macOS keeps its own name.
    assert_eq!(
        Target::parse("arm64-apple-macosx14.0").unwrap().os,
        TargetOs::MacOS
    );
}

#[test]
fn an_ios_build_is_an_arm64_device_and_a_check_defaults_to_arm64() {
    let build = |cpu| {
        Selection {
            os: Some(TargetOs::IOS),
            cpu,
            triple: None,
        }
        .build_target(TargetOs::MacOS, TargetCpu::X64, true)
    };

    assert_eq!(
        build(Some(TargetCpu::Arm64)).unwrap().unwrap().to_string(),
        "aarch64-apple-ios16.0"
    );
    assert!(
        build(None)
            .unwrap_err()
            .contains("x86_64-apple-ios-simulator")
    );

    let mut options = Options::host();

    select_os_cpu(&mut options, Some(TargetOs::IOS), None);
    assert_eq!(
        (options.os(), options.cpu()),
        (TargetOs::IOS, TargetCpu::Arm64)
    );
}

#[test]
fn an_android_build_is_native_for_both_cpus() {
    let build = |cpu| {
        Selection {
            os: Some(TargetOs::Android),
            cpu,
            triple: None,
        }
        .build_target(TargetOs::Linux, TargetCpu::X64, true)
    };

    assert_eq!(
        build(Some(TargetCpu::Arm64)).unwrap().unwrap().to_string(),
        "aarch64-unknown-linux-android24"
    );
    // Without `-cpu`, the x64 default every other OS has, which runs in the emulator.
    assert_eq!(build(None).unwrap().unwrap().cpu, TargetCpu::X64);
    assert!(
        build(Some(TargetCpu::X86))
            .unwrap_err()
            .contains("-cpu arm64")
    );
}

#[test]
fn effective_mode_targets_match_host_and_cross_defaults() {
    for host_cpu in [TargetCpu::X64, TargetCpu::Arm64] {
        let mut host = Options::host();

        host.os = TargetOs::MacOS;
        host.cpu = host_cpu;

        for (selection, native, os, cpu) in [
            (Selection::default(), true, TargetOs::MacOS, host_cpu),
            (
                Selection {
                    os: Some(TargetOs::MacOS),
                    ..Selection::default()
                },
                false,
                TargetOs::MacOS,
                host_cpu,
            ),
            (
                Selection {
                    os: Some(TargetOs::Linux),
                    ..Selection::default()
                },
                false,
                TargetOs::Linux,
                TargetCpu::X64,
            ),
            (
                Selection {
                    os: Some(TargetOs::Windows),
                    ..Selection::default()
                },
                true,
                TargetOs::Windows,
                TargetCpu::X64,
            ),
            (
                Selection {
                    os: Some(TargetOs::Wasm),
                    ..Selection::default()
                },
                true,
                TargetOs::Wasm,
                TargetCpu::Wasm,
            ),
            (
                Selection {
                    os: Some(TargetOs::Wasm),
                    cpu: Some(TargetCpu::Arm64),
                    ..Selection::default()
                },
                false,
                TargetOs::Wasm,
                TargetCpu::Wasm,
            ),
            (
                Selection {
                    os: Some(TargetOs::Wasm),
                    cpu: Some(TargetCpu::X64),
                    ..Selection::default()
                },
                false,
                TargetOs::Wasm,
                TargetCpu::Wasm,
            ),
            (
                Selection {
                    os: Some(TargetOs::Windows),
                    cpu: Some(TargetCpu::Arm64),
                    triple: Some("wasm64-unknown-wasi".into()),
                },
                true,
                TargetOs::Wasm,
                TargetCpu::Wasm,
            ),
        ] {
            let mut options = host.clone();

            selection.apply_for_mode(&mut options, native).unwrap();
            assert_eq!((options.os(), options.cpu()), (os, cpu));
        }

        let invalid = Selection {
            triple: Some("not-a-target".into()),
            ..Selection::default()
        };

        assert!(invalid.apply_for_mode(&mut host, true).is_err());
    }
}

#[test]
fn a_freestanding_target_is_the_none_operating_system() {
    let target = Target::parse("aarch64-none-elf").unwrap();

    assert!(target.is_freestanding());
    assert!(!Target::host().is_freestanding());
    assert_eq!(os_member(TargetOs::None), "NONE");
    assert_eq!(
        Target::new(TargetOs::None, TargetCpu::Arm64),
        target,
        "the usual environment of a freestanding target"
    );
}

#[test]
fn a_cortex_m_triple_is_a_freestanding_arm_target_with_the_hard_float_abi() {
    for (triple, core, cpu) in [
        ("thumbv7em-none-eabihf", CortexM::V7em, "cortex-m4"),
        ("thumbv8m.main-none-eabihf", CortexM::V8mMain, "cortex-m33"),
    ] {
        let target = Target::parse(triple).unwrap();

        assert_eq!(
            (target.os, target.cpu, target.abi),
            (TargetOs::None, TargetCpu::Arm, TargetAbi::CortexM(core)),
            "{triple}"
        );
        assert_eq!(target.to_string(), triple);
        assert_eq!(core.llvm_cpu(), cpu);
        assert_eq!(target.arch(), Some(crate::abi::Arch::Arm32));
        assert_eq!(target.data_layout().pointer_size, 4);
    }

    // Only the hard-float bare-metal triple is a target; Linux armv7 stays a different one.
    for triple in [
        "thumbv7em-none-eabi",
        "thumbv7em-none-elf",
        "thumbv7em-unknown-linux-gnueabihf",
        "thumbv8m.main-none-eabihf-extra",
    ] {
        assert!(Target::parse(triple).is_err(), "{triple}");
    }

    assert_eq!(
        Target::parse("armv7-unknown-linux-gnueabihf").unwrap().abi,
        TargetAbi::Gnu
    );
}

#[test]
fn names_round_trip() {
    for os in [
        TargetOs::Windows,
        TargetOs::Linux,
        TargetOs::MacOS,
        TargetOs::Wasm,
        TargetOs::None,
    ] {
        assert_eq!(parse_os(os_name(os)), Some(os));
    }

    for cpu in [TargetCpu::X64, TargetCpu::Arm64, TargetCpu::Wasm] {
        assert_eq!(parse_cpu(cpu_name(cpu)), Some(cpu));
    }
}

#[test]
fn another_os_defaults_to_x64_and_the_hosts_os_keeps_its_cpu() {
    let mut host = Options::host();

    host.cpu = TargetCpu::Arm64;
    let other = if host.os == TargetOs::Linux {
        TargetOs::MacOS
    } else {
        TargetOs::Linux
    };
    let mut options = host.clone();

    select_os_cpu(&mut options, Some(other), None);
    assert_eq!((options.os(), options.cpu()), (other, TargetCpu::X64));
    let mut options = host.clone();

    select_os_cpu(&mut options, Some(host.os), None);
    assert_eq!(options.cpu(), TargetCpu::Arm64);
    let mut options = host.clone();

    select_os_cpu(&mut options, Some(TargetOs::Wasm), None);
    assert_eq!(options.cpu(), TargetCpu::Wasm);
    let mut options = host.clone();

    select_os_cpu(&mut options, Some(other), Some(TargetCpu::Arm64));
    assert_eq!(options.cpu(), TargetCpu::Arm64);
    let mut options = host;

    select_os_cpu(&mut options, Some(TargetOs::None), None);
    assert_eq!(
        (options.os(), options.cpu()),
        (TargetOs::None, TargetCpu::Arm64)
    );
}

#[test]
fn triples_name_an_os_cpu_and_environment() {
    for (triple, os, cpu, abi, text) in [
        (
            "x86_64-pc-windows-msvc",
            TargetOs::Windows,
            TargetCpu::X64,
            TargetAbi::Msvc,
            "x86_64-pc-windows-msvc",
        ),
        (
            "aarch64-w64-mingw32",
            TargetOs::Windows,
            TargetCpu::Arm64,
            TargetAbi::Gnu,
            "aarch64-pc-windows-gnu",
        ),
        (
            "x86_64-apple-darwin",
            TargetOs::MacOS,
            TargetCpu::X64,
            TargetAbi::Apple,
            "x86_64-apple-darwin",
        ),
        (
            "arm64-apple-macosx",
            TargetOs::MacOS,
            TargetCpu::Arm64,
            TargetAbi::Apple,
            "aarch64-apple-darwin",
        ),
        (
            "aarch64-unknown-linux-gnu",
            TargetOs::Linux,
            TargetCpu::Arm64,
            TargetAbi::Gnu,
            "aarch64-unknown-linux-gnu",
        ),
        (
            "x86_64-unknown-linux-musl",
            TargetOs::Linux,
            TargetCpu::X64,
            TargetAbi::Musl,
            "x86_64-unknown-linux-musl",
        ),
        (
            "aarch64-none-elf",
            TargetOs::None,
            TargetCpu::Arm64,
            TargetAbi::Unknown,
            "aarch64-none-elf",
        ),
        (
            "wasm32-unknown-unknown",
            TargetOs::Wasm,
            TargetCpu::Wasm,
            TargetAbi::Unknown,
            "wasm32-unknown-unknown",
        ),
        (
            "wasm64-unknown-wasi",
            TargetOs::Wasm,
            TargetCpu::Wasm,
            TargetAbi::Wasi,
            "wasm64-unknown-wasi",
        ),
        (
            "wasm32-web",
            TargetOs::Wasm,
            TargetCpu::Wasm,
            TargetAbi::Web,
            "wasm32-unknown-web",
        ),
    ] {
        let target = Target::parse(triple).unwrap();

        assert_eq!(
            (target.os, target.cpu, target.abi),
            (os, cpu, abi),
            "{triple}"
        );
        assert_eq!(target.to_string(), text, "{triple}");
        assert_eq!(Target::parse(text), Ok(target), "{triple}");
    }

    assert!(Target::parse("riscv64-unknown-linux-gnu").is_err());
    assert!(Target::parse("x86_64-unknown-freebsd").is_err());
    // A freestanding target needs a CPU jaic has an embedded ABI for.
    assert!(Target::parse("x86_64-none-elf").is_err());
    assert!(Target::parse("aarch64-none").is_err());
}

#[test]
fn calling_conventions_follow_the_target() {
    use crate::abi::Arch;

    for (triple, arch) in [
        ("x86_64-pc-windows-msvc", Some(Arch::Win64)),
        ("x86_64-w64-windows-gnu", Some(Arch::Win64)),
        ("aarch64-pc-windows-gnu", Some(Arch::Win64Arm)),
        ("aarch64-unknown-linux-gnu", Some(Arch::Aarch64)),
        ("aarch64-none-elf", Some(Arch::Aarch64)),
        ("x86_64-unknown-linux-gnu", Some(Arch::X86_64)),
        ("wasm64-unknown-unknown", Some(Arch::Wasm)),
        ("wasm32-unknown-unknown", Some(Arch::Wasm)),
    ] {
        assert_eq!(Target::parse(triple).unwrap().arch(), arch, "{triple}");
    }
}

/// The `long` time fields follow C's `long`, except on wasm32, whose stdlib C library keeps
/// them 8 bytes: the sandbox and the thread calls read `timespec` by this one width.
#[test]
fn time_fields_have_the_stdlib_c_library_width() {
    for (triple, long, time_long) in [
        ("x86_64-unknown-linux-gnu", 8, 8),
        ("i686-unknown-linux-gnu", 4, 4),
        ("armv7-unknown-linux-gnueabihf", 4, 4),
        ("wasm32-wasi", 4, 8),
        ("x86_64-pc-windows-msvc", 4, 4),
    ] {
        let c = Target::parse(triple).unwrap().data_layout().c;

        assert_eq!((c.long, c.time_long), (long, time_long), "{triple}");
    }
}

/// `i686` is 32-bit x86 on Linux with 4-byte pointers, `s64` and `float64` aligned to 4 and
/// a 12-byte `long double`; any other OS is refused.
#[test]
fn i686_linux_is_a_32_bit_x86_target() {
    for triple in [
        "i686-unknown-linux-gnu",
        "i686-unknown-linux-musl",
        "i386-linux-gnu",
    ] {
        let target = Target::parse(triple).unwrap();

        assert_eq!((target.os, target.cpu), (TargetOs::Linux, TargetCpu::X86));
        let layout = target.data_layout();

        assert_eq!(
            (layout.pointer_size, layout.c.long, layout.c.size_t),
            (4, 4, 4)
        );
        assert_eq!((layout.int_align_of(8), layout.float_align_of(8)), (4, 4));
        assert_eq!((layout.f80_size, layout.f80_align), (12, 4));
    }

    assert_eq!(
        Target::parse("i686-unknown-linux-musl")
            .unwrap()
            .to_string(),
        "i686-unknown-linux-musl"
    );
    assert!(Target::parse("i686-pc-windows-msvc").is_err());
    assert!(Target::parse("i686-apple-darwin").is_err());
}

#[test]
fn a_triple_with_a_misspelled_or_unknown_ending_is_refused() {
    for triple in [
        "x86_64-linux-gnuu",
        "x86_64-unknown-linux-gnux32",
        "aarch64-linux-foo",
        "aarch64-unknown-linux-gnu-extra",
        "armv7-unknown-linux-foo-gnueabihf",
        "x86_64-pc-windows-mscv",
        "x86_64-pc-windows-gnuu",
        "aarch64-linux-android-gnu",
        "arm64-apple-tvos",
        "arm64-apple-macosy",
        "arm64-apple-ios-macabi",
    ] {
        let error = Target::parse(triple).expect_err(triple);

        assert!(error.contains(triple), "{error}");
    }

    // The vendor is free text, and versions follow Apple's systems.
    for triple in [
        "x86_64-redhat-linux-gnu",
        "x86_64-alpine-linux-musl",
        "aarch64-linux",
        "x86_64-w64-mingw32",
        "x86_64-w64-windows-gnu",
        "aarch64-pc-windows-gnullvm",
        "arm64-apple-macosx11.0",
        "aarch64-macos",
        "x86_64-apple-darwin23.1.0",
        "arm64-apple-ios-sim",
    ] {
        Target::parse(triple).expect(triple);
    }
}
