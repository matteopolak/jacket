//! Ours: the explicit arm64 Linux runner (`qemu-aarch64 -L <sysroot>`) runs a program linked by
//! `aarch64-linux-gnu-gcc`. A missing tool fails with the install hint; it never skips.
use jaic::target::{Target, TargetCpu, TargetOs};
use test_support::direct::{Input, Via, run};

#[test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "runs arm64 Linux programs, natively or under qemu-aarch64: needs a Linux host"
)]
fn an_arm64_program_runs_under_qemu() {
    let target = Target::new(TargetOs::Linux, TargetCpu::Arm64);
    let ran = run(
        Input::Assembly(
            "\t.text\n\t.globl jaic_main\n\t.type jaic_main, %function\njaic_main:\n\tmov x0, #42\n\tret\n",
        ),
        target,
        Via::TextAsm,
    )
    .unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(
        (ran.status, ran.stdout.as_str()),
        (Some(0), "42\n"),
        "{}",
        ran.stderr
    );
}
