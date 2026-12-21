//! Ours: `jaic_direct::supports` names the targets the scan in `check.rs` lowers: x86-64 on Linux,
//! Android, macOS and Windows, arm64 on Linux, macOS and Windows, and wasm.

use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_direct::supports;

#[test]
fn the_targets_the_backend_writes_are_supported() {
    for (os, cpu) in [
        (TargetOs::Linux, TargetCpu::X64),
        (TargetOs::Android, TargetCpu::X64),
        (TargetOs::MacOS, TargetCpu::X64),
        (TargetOs::Windows, TargetCpu::X64),
        (TargetOs::Linux, TargetCpu::Arm64),
        (TargetOs::MacOS, TargetCpu::Arm64),
        (TargetOs::Windows, TargetCpu::Arm64),
        (TargetOs::Wasm, TargetCpu::Wasm),
    ] {
        assert!(supports(Target::new(os, cpu)), "{os:?} {cpu:?}");
    }
}

#[test]
fn the_targets_it_refuses_are_not() {
    for (os, cpu) in [
        (TargetOs::IOS, TargetCpu::Arm64),
        (TargetOs::Android, TargetCpu::Arm64),
        (TargetOs::None, TargetCpu::Arm64),
        (TargetOs::Linux, TargetCpu::X86),
        (TargetOs::Linux, TargetCpu::Arm),
        (TargetOs::Linux, TargetCpu::S390x),
        (TargetOs::Linux, TargetCpu::PowerPc64),
        (TargetOs::None, TargetCpu::Avr),
    ] {
        assert!(!supports(Target::new(os, cpu)), "{os:?} {cpu:?}");
    }
}
