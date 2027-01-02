//! Ours: whole objects from `emit_objects` with debug information, for ELF, Mach-O and COFF on
//! both CPUs, read back by `llvm-dwarfdump --verify` (DWARF) and `llvm-readobj --codeview`
//! (Windows MSVC). The Mach-O and COFF objects cannot be linked or run here.
use std::path::{Path, PathBuf};
use std::process::Command;

use jaic::ir::{
    BinOp, Builder, Conv, DebugScope, DebugType, DebugTypeKind, DebugVar, FuncDebug, Program, Sig,
    Ty,
};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_native::Options;


/// `f(x, y)`: `x` and `y` in slots named by the debug record, three statements on lines 10 to 12.
fn program() -> Program {
    let mut program = Program::default();
    let sig = Sig {
        params: vec![Ty::I64, Ty::I64],
        returns: vec![Ty::I64],
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    };
    let id = program.reserve_func_with_sig("f".into(), sig.clone(), 1);
    let mut b = Builder::new("f".into(), sig);
    let (x, y) = (b.param(0), b.param(1));
    let (sx, sy) = (b.slot(8, 8), b.slot(8, 8));
    let (ax, ay) = (b.slot_addr(sx), b.slot_addr(sy));

    b.loc(0, 10, 1, 0);
    b.store(Ty::I64, ax, x);
    b.store(Ty::I64, ay, y);
    b.loc(0, 11, 5, 1);
    let (lx, ly) = (b.load(Ty::I64, ax), b.load(Ty::I64, ay));
    let sum = b.bin(BinOp::Add, Ty::I64, lx, ly);

    b.loc(0, 12, 5, 1);
    b.ret(vec![sum]);

    let mut func = b.finish();
    let var = |name: &str, addr, arg, scope, line| DebugVar {
        name: name.into(),
        ty: 1,
        addr,
        arg,
        indirect: false,
        scope,
        lends: false,
        file: 0,
        line,
        col: 1,
    };

    func.debug = Some(Box::new(FuncDebug {
        name: "f".into(),
        file: 0,
        line: 10,
        result: None,
        scopes: vec![
            DebugScope {
                parent: 0,
                line: 10,
                col: 1,
            },
            DebugScope {
                parent: 0,
                line: 11,
                col: 4,
            },
        ],
        vars: vec![var("x", ax, 1, 0, 10), var("y", ay, 2, 0, 10)],
    }));
    program.funcs[id.0 as usize] = Some(func);
    program
        .file_paths
        .push(source_file().to_string_lossy().into_owned());
    program.debug_types.insert(
        1,
        DebugType {
            name: "s64".into(),
            size: 8,
            align: 8,
            kind: DebugTypeKind::Int {
                signed: true,
            },
            scope: None,
        },
    );
    test_support::direct::export_entry(&mut program, id);
    program
}

/// A source file that exists, so `CodeView` can checksum it: its text is `SOURCE`.
fn source_file() -> PathBuf {
    static FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

    FILE.get_or_init(|| {
        let path =
            std::env::temp_dir().join(format!("jaic-direct-main-{}.jai", std::process::id()));

        std::fs::write(&path, SOURCE).unwrap();
        path
    })
    .clone()
}

/// What the file holds; its MD5 is `SOURCE_MD5`, as `llvm-readobj` spells the bytes.
const SOURCE_MD5: &str = "(12 EB 37 19 DC FD A5 11 6F C2 9D 18 52 57 45 49)";
const SOURCE: &str = "main :: () {}\n";

fn object(target: Target, debug_info: bool) -> (PathBuf, test_support::TempDir) {
    let dir = test_support::TempDir::new("direct-debug-objects");
    let path = dir.join("o.o");
    let options = Options {
        target: Some(target),
        debug_info,
        ..Options::default()
    };

    jaic_direct::emit_objects(&mut program(), &options, &path).unwrap_or_else(|e| panic!("{e:?}"));
    (path, dir)
}

fn tool(name: &str, args: &[&str], file: &Path) -> String {
    let out = Command::new(jacket_config::llvm::tool(name).unwrap_or_else(|e| panic!("{e}")))
        .args(args)
        .arg(file)
        .output()
        .unwrap_or_else(|e| panic!("{name} could not run: {e}"));
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();

    text.push_str(&String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success(), "{name} {args:?}:\n{text}");
    text
}

/// A verified object with the function, its two parameters and its three lines.
fn dwarf(target: Target) {
    let (path, _dir) = object(target, true);
    let verify = tool("llvm-dwarfdump", &["--verify"], &path);

    assert!(verify.contains("No errors."), "{verify}");

    let info = tool("llvm-dwarfdump", &["--debug-info", "--debug-line"], &path);

    for want in [
        "DW_AT_producer\t(\"jaic (direct)\")",
        "DW_AT_name\t(\"f\")",
        "DW_TAG_formal_parameter",
        "DW_AT_name\t(\"x\")",
        "DW_AT_name\t(\"y\")",
        "DW_AT_name\t(\"s64\")",
        "DW_AT_external\t(true)",
    ] {
        assert!(info.contains(want), "missing {want}\n{info}");
    }

    for line in ["10", "11", "12"] {
        assert!(
            info.lines()
                .any(|l| l.starts_with("0x") && l.split_whitespace().nth(1) == Some(line)),
            "no row for line {line}\n{info}"
        );
    }
}

#[test]
fn linux_x64_objects_have_verified_dwarf() {
    dwarf(Target::new(TargetOs::Linux, TargetCpu::X64));
}

#[test]
fn linux_arm64_objects_have_verified_dwarf() {
    dwarf(Target::new(TargetOs::Linux, TargetCpu::Arm64));
}

#[test]
fn macos_x64_objects_have_verified_dwarf() {
    dwarf(Target::new(TargetOs::MacOS, TargetCpu::X64));
}

#[test]
fn macos_arm64_objects_have_verified_dwarf() {
    dwarf(Target::new(TargetOs::MacOS, TargetCpu::Arm64));
}

/// An object built without debug information has no debug sections.
#[test]
fn without_debug_info_there_are_no_debug_sections() {
    let (path, _dir) = object(Target::new(TargetOs::Linux, TargetCpu::X64), false);
    let sections = tool("llvm-readobj", &["--sections"], &path);

    assert!(!sections.contains(".debug_"), "{sections}");
}

fn codeview(cpu: TargetCpu) {
    let (path, _dir) = object(Target::windows(cpu, true), true);
    let text = tool("llvm-readobj", &["--codeview"], &path);

    for want in ["f", "x", "y", "jaic-direct-main-", "s64"] {
        assert!(text.contains(want), "missing {want}\n{text}");
    }

    // The file is listed with its MD5, as clang writes it.
    assert!(text.contains("ChecksumKind: MD5"), "{text}");
    assert!(text.contains(SOURCE_MD5), "{text}");
}

#[test]
fn windows_x64_objects_have_codeview() {
    codeview(TargetCpu::X64);
}

#[test]
fn windows_arm64_objects_have_codeview() {
    codeview(TargetCpu::Arm64);
}

/// windows-gnu keeps DWARF in the PE image, where an address does not fit a 4-byte offset: the
/// offsets between debug sections are section-relative.
#[test]
fn windows_gnu_objects_have_section_relative_debug_offsets() {
    for (cpu, relocation) in [
        (TargetCpu::X64, "IMAGE_REL_AMD64_SECREL"),
        (TargetCpu::Arm64, "IMAGE_REL_ARM64_SECREL"),
    ] {
        let target = Target::parse(match cpu {
            TargetCpu::X64 => "x86_64-pc-windows-gnu",
            _ => "aarch64-pc-windows-gnu",
        })
        .unwrap();
        let (path, _dir) = object(target, true);
        let text = tool("llvm-readobj", &["--relocations"], &path);
        let debug_info = text
            .split("Section (")
            .find(|section| section.contains(".debug_info"))
            .expect("a .debug_info section with relocations");

        assert!(debug_info.contains(relocation), "{debug_info}");
        assert!(!debug_info.contains("_ADDR32 "), "{debug_info}");
    }
}
