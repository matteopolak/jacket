//! Ours: the x64 Windows writer's `.pdata` and `.xdata`, assembled by clang and decoded by
//! `llvm-readobj --unwind`, describe the frame pointer and nothing after it; functions of one shape
//! share an `UNWIND_INFO`.
mod unwind_support;

use jaic_object::{Format, Machine, ObjectError};
use unwind_support::{SIZES, assemble, build, dir, framed, frameless, llvm, spec};

const TRIPLE: &str = "x86_64-pc-windows-msvc";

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

/// What describes a framed function: the prologue ends once the frame pointer is set, and the
/// allocation after it is undone by restoring `rsp` from that pointer.
const FRAMED: [&str; 5] = [
    "PrologSize: 4",
    "FrameRegister: RBP (0x5)",
    "UnwindCodeCount: 2",
    "0x04: SET_FPREG reg=RBP, offset=0x0",
    "0x01: PUSH_NONVOL reg=RBP",
];

#[test]
fn no_code_follows_the_frame_pointer_whatever_the_size() {
    // LLDB adds every described allocation to the frame pointer's offset, which is right only for
    // one made before the pointer is set, so a code for a later one loses the caller frames.
    let frames: Vec<_> = SIZES
        .iter()
        .map(|&size| framed(Machine::X64, size, &[]))
        .collect();
    let text = build(&spec(Format::Coff, Machine::X64), &frames).unwrap();
    let dir = dir("x64");
    let object = assemble(&dir, TRIPLE, &text);
    let funcs = decode(&llvm("llvm-readobj", &["--unwind"], &object));

    assert_eq!(funcs.len(), frames.len());

    for (i, func) in funcs.iter().enumerate() {
        assert_eq!(func.name, format!("f{i}"));
        assert_eq!(func.lines, FRAMED, "function f{i} of frame {:?}", frames[i]);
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
        frameless(),
        framed(Machine::X64, 4096, &[]),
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
    // Two infos in `.xdata`, not three.
    assert_eq!(
        text.lines()
            .filter(|l| l.starts_with(".Lunwind.") && l.ends_with(':'))
            .count(),
        2
    );
}

#[test]
fn a_saved_register_is_refused() {
    // Its slot is below the frame pointer, and a save's offset counts up from it.
    let spec = spec(Format::Coff, Machine::X64);
    let err = build(&spec, &[framed(Machine::X64, 16, &[(3, 16)])]).unwrap_err();

    assert!(matches!(err, ObjectError::Missing { .. }), "{err}");
    assert!(err.to_string().contains("saved register"), "{err}");
}
