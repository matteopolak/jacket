//! Ours: the arm64 Windows writer's `.pdata` and `.xdata`, assembled by clang and decoded by
//! `llvm-readobj --unwind`: a frame that is only the frame record is packed, any other frame has
//! unwind codes whose sizes and saves match the frame.
mod unwind_support;

use jaic_object::{Format, Machine};
use unwind_support::{assemble, build, dir, framed, frameless, llvm, spec};

const TRIPLE: &str = "aarch64-pc-windows-msvc";

/// The lines of each function of `llvm-readobj --unwind` that say how it unwinds, with runs of
/// blanks squeezed.
fn decode(text: &str) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut codes = false;

    for line in text.lines().map(str::trim) {
        if line.starts_with("Function: ") {
            out.push(Vec::new());
        } else if line == "Prologue [" {
            codes = true;
        } else if line == "]" {
            codes = false;
        } else if codes
            || line.starts_with("FunctionLength")
            || line.starts_with("CR:")
            || line.starts_with("FrameSize:")
            || line.starts_with("ExceptionRecord:")
        {
            let line = line.split_whitespace().collect::<Vec<_>>().join(" ");

            out.last_mut().unwrap().push(line);
        }
    }

    out
}

fn packed(cr: u32, size: u32, code: &[&str]) -> Vec<String> {
    let mut lines = vec![
        "FunctionLength: 64".to_string(),
        format!("CR: {cr}"),
        format!("FrameSize: {size}"),
    ];

    lines.extend(code.iter().map(ToString::to_string));
    lines
}

fn unpacked(code: &[&str]) -> Vec<String> {
    let mut lines = vec!["FunctionLength: 64".to_string()];

    lines.extend(code.iter().map(ToString::to_string));
    lines
}

fn decoded(frames: &[jaic_object::FrameDesc]) -> Vec<Vec<String>> {
    let text = build(&spec(Format::Coff, Machine::A64), frames).unwrap();
    let dir = dir("a64");
    let funcs = decode(&llvm(
        "llvm-readobj",
        &["--unwind"],
        &assemble(&dir, TRIPLE, &text),
    ));

    // The pointer to the `.xdata` record is the only line that differs between records, drop it.
    funcs
        .into_iter()
        .map(|f| {
            f.into_iter()
                .filter(|l| !l.starts_with("ExceptionRecord:"))
                .collect()
        })
        .collect()
}

#[test]
fn frames_without_saves_decode() {
    let frames: Vec<_> = [0, 16, 4096, 1_000_000]
        .map(|size| framed(Machine::A64, size, &[]))
        .into();

    assert_eq!(
        decoded(&frames),
        [
            packed(3, 16, &["mov x29, sp", "stp x29, lr, [sp, #-16]!", "end"]),
            unpacked(&[
                "0x01 ; sub sp, #16",
                "0xe1 ; mov fp, sp",
                "0x81 ; stp x29, x30, [sp, #-16]!",
                "0xe4 ; end",
            ]),
            unpacked(&[
                "0xc100 ; sub sp, #4096",
                "0xe1 ; mov fp, sp",
                "0x81 ; stp x29, x30, [sp, #-16]!",
                "0xe4 ; end",
            ]),
            unpacked(&[
                "0xe000f424 ; sub sp, #1000000",
                "0xe1 ; mov fp, sp",
                "0x81 ; stp x29, x30, [sp, #-16]!",
                "0xe4 ; end",
            ]),
        ]
    );
}

#[test]
fn frames_with_saves_decode() {
    // `x19` 8 below the frame pointer, `x20` 16 below: two single saves. `x19` 16 below and `x20`
    // 8 below are one `stp x19, x20`.
    let singles = [(19, 8), (20, 16)];
    let pair = [(19, 16), (20, 8)];
    let tail = [
        "0xe1 ; mov fp, sp",
        "0x81 ; stp x29, x30, [sp, #-16]!",
        "0xe4 ; end",
    ];
    let join = |head: &[&str]| -> Vec<String> {
        let all: Vec<&str> = head.iter().chain(&tail).copied().collect();

        unpacked(&all)
    };
    let frames = [
        framed(Machine::A64, 16, &singles),
        framed(Machine::A64, 16, &pair),
        framed(Machine::A64, 4096, &singles),
        framed(Machine::A64, 1_000_000, &singles),
        framed(Machine::A64, 1_000_000, &pair),
        framed(Machine::A64, 32, &[(19, 32), (21, 16), (40, 8)]),
    ];

    assert_eq!(
        decoded(&frames),
        [
            join(&[
                "0xd040 ; str x20, [sp, #0]",
                "0xd001 ; str x19, [sp, #8]",
                "0x01 ; sub sp, #16",
            ]),
            join(&["0xc800 ; stp x19, x20, [sp, #0]", "0x01 ; sub sp, #16"]),
            // The allocation is described in two parts to keep the saves within reach.
            join(&[
                "0xc0ff ; sub sp, #4080",
                "0xd040 ; str x20, [sp, #0]",
                "0xd001 ; str x19, [sp, #8]",
                "0x01 ; sub sp, #16",
            ]),
            join(&[
                "0xe000f423 ; sub sp, #999984",
                "0xd040 ; str x20, [sp, #0]",
                "0xd001 ; str x19, [sp, #8]",
                "0x01 ; sub sp, #16",
            ]),
            join(&[
                "0xe000f423 ; sub sp, #999984",
                "0xc800 ; stp x19, x20, [sp, #0]",
                "0x01 ; sub sp, #16",
            ]),
            join(&[
                "0xd000 ; str x19, [sp, #0]",
                "0xd082 ; str x21, [sp, #16]",
                "0xdc03 ; str d8, [sp, #24]",
                "0x02 ; sub sp, #32",
            ]),
        ]
    );
}

#[test]
fn a_frameless_helper_is_packed_without_a_frame() {
    assert_eq!(
        decoded(&[frameless()]),
        [vec![
            "FunctionLength: 16".to_string(),
            "CR: 0".into(),
            "FrameSize: 0".into(),
            "end".into(),
        ]]
    );
}

#[test]
fn a_frame_a_code_cannot_reach_is_an_error() {
    let spec = spec(Format::Coff, Machine::A64);
    // Saves 1,000 bytes apart cannot both be within 504 of one stack-pointer position.
    let err = build(&spec, &[framed(Machine::A64, 4096, &[(19, 8), (20, 1000)])]).unwrap_err();

    assert!(
        err.to_string()
            .contains("more than a register-save code reaches"),
        "{err}"
    );

    let err = build(&spec, &[framed(Machine::A64, 16, &[(9, 8)])]).unwrap_err();

    assert!(err.to_string().contains("callee-saved"), "{err}");
}
