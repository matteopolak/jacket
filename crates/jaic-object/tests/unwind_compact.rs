//! Ours: the Mach-O writer's `__compact_unwind` entries, assembled by clang and decoded by
//! `llvm-objdump --unwind-info`: frame-pointer mode for every frame size on both ISAs, the saved
//! registers in the order the format lists them, the frameless mode for helpers, and a refusal for
//! saves the encoding cannot place.
mod unwind_support;

use jaic_object::{Format, FrameDesc, Machine};
use unwind_support::{SIZES, assemble, build, dir, framed, frameless, llvm, spec};

/// (length, encoding) of each entry of `llvm-objdump --unwind-info`, in order.
fn entries(machine: Machine, frames: &[FrameDesc]) -> Vec<(String, String)> {
    let triple = match machine {
        Machine::X64 => "x86_64-apple-macos",
        _ => "arm64-apple-macos",
    };
    let text = build(&spec(Format::MachO, machine), frames).unwrap();
    let dir = dir("compact");
    let out = llvm(
        "llvm-objdump",
        &["--unwind-info"],
        &assemble(&dir, triple, &text),
    );
    let mut length = String::new();
    let mut found = Vec::new();

    for line in out.lines().map(str::trim) {
        if let Some(v) = line.strip_prefix("length:") {
            length = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("compact encoding:") {
            found.push((std::mem::take(&mut length), v.trim().to_string()));
        }
    }

    found
}

fn entry(length: u32, encoding: u32) -> (String, String) {
    (format!("{length:#x}"), format!("{encoding:#010x}"))
}

#[test]
fn x64_frames_are_rbp_frames() {
    // rbx, r12, r13, r14, r15 from the lowest address up.
    let five = [(3, 40), (12, 32), (13, 24), (14, 16), (15, 8)];
    let mut frames: Vec<_> = SIZES.map(|s| framed(Machine::X64, s, &[])).into();

    frames.push(framed(Machine::X64, 4096, &[(3, 16), (12, 8)]));
    frames.push(framed(Machine::X64, 1_000_000, &five));
    frames.push(frameless());

    let mut want: Vec<_> = (0..4).map(|_| entry(64, 0x0100_0000)).collect();

    // Two saves: offset 2 slots, `rbx` = 1 then `r12` = 2 in 3-bit fields.
    want.push(entry(64, 0x0100_0000 | 2 << 16 | 1 | 2 << 3));
    want.push(entry(
        64,
        0x0100_0000 | 5 << 16 | 1 | 2 << 3 | 3 << 6 | 4 << 9 | 5 << 12,
    ));
    want.push(entry(16, 0x0200_0000));

    assert_eq!(entries(Machine::X64, &frames), want);
}

#[test]
fn a64_frames_are_frame_mode() {
    let pairs = [(19, 8), (20, 16), (21, 24), (22, 32), (40, 40), (41, 48)];
    let mut frames: Vec<_> = SIZES.map(|s| framed(Machine::A64, s, &[])).into();

    frames.push(framed(Machine::A64, 4096, &[(19, 8), (20, 16)]));
    frames.push(framed(Machine::A64, 1_000_000, &pairs));
    frames.push(frameless());

    let mut want: Vec<_> = (0..4).map(|_| entry(64, 0x0400_0000)).collect();

    // `x19_x20` is flag 1, `x21_x22` flag 2, `d8_d9` flag 0x100.
    want.push(entry(64, 0x0400_0001));
    want.push(entry(64, 0x0400_0000 | 1 | 2 | 0x100));
    want.push(entry(16, 0x0200_0000));

    assert_eq!(entries(Machine::A64, &frames), want);
}

#[test]
fn saves_the_encoding_cannot_place_are_errors() {
    let x64 = spec(Format::MachO, Machine::X64);
    let a64 = spec(Format::MachO, Machine::A64);

    for (spec, machine, saved) in [
        // Not just below the frame record.
        (&x64, Machine::X64, vec![(3, 24)]),
        // `rax` cannot be restored.
        (&x64, Machine::X64, vec![(0, 8)]),
        // Six saves.
        (
            &x64,
            Machine::X64,
            vec![(3, 48), (12, 40), (13, 32), (14, 24), (15, 16), (15, 8)],
        ),
        // Half a pair.
        (&a64, Machine::A64, vec![(19, 8)]),
        // A pair in the wrong order.
        (&a64, Machine::A64, vec![(19, 16), (20, 8)]),
    ] {
        let err = build(spec, &[framed(machine, 64, &saved)]).unwrap_err();

        assert!(
            err.to_string().contains("compact unwind cannot describe"),
            "{saved:?}: {err}"
        );
    }
}
