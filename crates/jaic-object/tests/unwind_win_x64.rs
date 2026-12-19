//! Ours: the x64 Windows writer's `.pdata` and `.xdata`, assembled by clang and decoded by
//! `llvm-readobj --unwind`, give the codes a frame of each size needs; functions of one shape share
//! an `UNWIND_INFO`.
mod unwind_support;

use jaic_object::{Format, Machine, ObjectError};
use unwind_support::{SIZES, assemble, build, dir, framed, frameless, llvm, spec};

const TRIPLE: &str = "x86_64-pc-windows-msvc";
/// `rbx` at 16 below the frame pointer, `r12` at 8.
const SAVES: [(u8, u32); 2] = [(3, 16), (12, 8)];

/// One function of `llvm-readobj --unwind`: its name, the lines of its unwind info and its address.
struct Func {
    name: String,
    info_address: String,
    lines: Vec<String>,
}

fn decode(text: &str) -> Vec<Func> {
    let mut out: Vec<Func> = Vec::new();
    let mut codes = false;

    for line in text.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("StartAddress: ") {
            let name = rest.split_whitespace().next().unwrap();

            out.push(Func {
                name: name.to_string(),
                info_address: String::new(),
                lines: Vec::new(),
            });
        } else if let Some(rest) = line.strip_prefix("UnwindInfoAddress: ") {
            // `.xdata +0xC (0x14)`: the target without the field's own address.
            let target = rest.split(" (").next().unwrap();

            out.last_mut().unwrap().info_address = target.to_string();
        } else if line == "UnwindCodes [" {
            codes = true;
        } else if line == "]" {
            codes = false;
        } else if codes
            || line.starts_with("PrologSize")
            || line.starts_with("UnwindCodeCount")
            || line.starts_with("FrameRegister")
        {
            out.last_mut().unwrap().lines.push(line.to_string());
        }
    }

    out
}

/// What the format says a frame of `size` bytes with `saved` registers is described by.
fn expected(size: u32, saved: bool) -> Vec<String> {
    let prolog = match size {
        0 => 4,
        1..=127 => 8,
        _ => 11,
    };
    let mut lines = Vec::new();
    let mut slots = 0;

    if saved {
        for (name, below) in [("RBX", 16), ("R12", 8)] {
            let offset = size - below;

            // 32-bit offsets take two more slots; the 16-bit form is scaled by 8.
            let far = offset / 8 > 0xffff;

            slots += if far {
                3
            } else {
                2
            };
            lines.push(format!(
                "0x{prolog:02X}: SAVE_NONVOL{} reg={name}, offset={offset:#X}",
                if far {
                    "_FAR"
                } else {
                    ""
                }
            ));
        }
    }

    match size {
        0 => {}
        1..=128 => {
            slots += 1;
            lines.push(format!("0x{prolog:02X}: ALLOC_SMALL size={size}"));
        }
        _ => {
            slots += if size / 8 > 0xffff {
                3
            } else {
                2
            };
            lines.push(format!("0x{prolog:02X}: ALLOC_LARGE size={size}"));
        }
    }

    lines.push("0x04: SET_FPREG reg=RBP, offset=0x0".into());
    lines.push("0x01: PUSH_NONVOL reg=RBP".into());
    slots += 2;

    let mut all = vec![
        format!("PrologSize: {prolog}"),
        "FrameRegister: RBP (0x5)".into(),
        format!("UnwindCodeCount: {slots}"),
    ];

    all.extend(lines);
    all
}

#[test]
fn every_frame_size_decodes() {
    let mut frames = Vec::new();
    let mut want = Vec::new();

    for size in SIZES {
        frames.push(framed(Machine::X64, size, &[]));
        want.push(expected(size, false));

        if size >= 16 {
            frames.push(framed(Machine::X64, size, &SAVES));
            want.push(expected(size, true));
        }
    }

    let text = build(&spec(Format::Coff, Machine::X64), &frames).unwrap();
    let dir = dir("x64");
    let object = assemble(&dir, TRIPLE, &text);
    let funcs = decode(&llvm("llvm-readobj", &["--unwind"], &object));

    assert_eq!(funcs.len(), frames.len());

    for (i, (func, want)) in funcs.iter().zip(&want).enumerate() {
        assert_eq!(func.name, format!("f{i}"));

        assert_eq!(&func.lines, want, "function f{i} of frame {:?}", frames[i]);
    }
}

#[test]
fn a_frameless_helper_has_no_codes() {
    let text = build(&spec(Format::Coff, Machine::X64), &[frameless()]).unwrap();
    let dir = dir("x64-leaf");
    let funcs = decode(&llvm(
        "llvm-readobj",
        &["--unwind"],
        &assemble(&dir, TRIPLE, &text),
    ));

    assert_eq!(funcs.len(), 1);
    assert_eq!(
        funcs[0].lines,
        ["PrologSize: 0", "FrameRegister: -", "UnwindCodeCount: 0"]
    );
}

#[test]
fn equal_shapes_share_one_unwind_info() {
    let frames = [
        framed(Machine::X64, 16, &[]),
        framed(Machine::X64, 4096, &[]),
        framed(Machine::X64, 16, &[]),
        framed(Machine::X64, 4096, &SAVES),
    ];
    let text = build(&spec(Format::Coff, Machine::X64), &frames).unwrap();
    let dir = dir("x64-share");
    let funcs = decode(&llvm(
        "llvm-readobj",
        &["--unwind"],
        &assemble(&dir, TRIPLE, &text),
    ));
    let at: Vec<_> = funcs.iter().map(|f| f.info_address.as_str()).collect();

    assert_eq!(at[0], at[2]);
    assert_ne!(at[0], at[1]);
    assert_ne!(at[1], at[3]);
    // Three infos in `.xdata`, not four.
    assert_eq!(
        text.lines()
            .filter(|l| l.starts_with(".Lunwind.") && l.ends_with(':'))
            .count(),
        3
    );
}

#[test]
fn a_frame_the_format_cannot_describe_is_an_error() {
    let spec = spec(Format::Coff, Machine::X64);

    // A save outside the frame.
    let err = build(&spec, &[framed(Machine::X64, 16, &[(3, 24)])]).unwrap_err();

    assert!(matches!(err, ObjectError::Missing { .. }), "{err}");

    // The stack pointer is not a register to save.
    let err = build(&spec, &[framed(Machine::X64, 16, &[(4, 8)])]).unwrap_err();

    assert!(err.to_string().contains("cannot be saved"), "{err}");
}
