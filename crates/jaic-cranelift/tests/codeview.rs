//! `CodeView` in Cranelift's Windows objects: procedures, lexical blocks, variables, line tables
//! and natvis-compatible type names, read back with `llvm-readobj` and merged into a PDB.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::{TargetCpu, TargetOs};
use object::{Object as _, ObjectSection as _};
use test_support::process::checked;
use test_support::{TempDir, toolchain};

const SOURCE: &str = r"
Point :: struct { x: s32; y: float; }
Color :: enum u8 { RED; GREEN :: 5; BLUE; }
Flags :: enum_flags u16 { A; B; C; }

counter: s64 = 7;

helper :: (p: Point, xs: [] s64, mode: Color) -> s64 {
    total: s64 = p.x;
    for xs {
        doubled := it * 2;
        total += doubled;
    }
    flags := Flags.A | .C;
    return total + cast(s64) mode + cast(s64) flags;
}

main :: () {
    p := Point.{3, 1.5};
    arr: [4] s64 = .[1, 2, 3, 4];
    counter += helper(p, arr, .GREEN);
}
";

fn emit(dir: &Path) -> PathBuf {
    let mut options = Options::host();

    options.os = TargetOs::Windows;
    options.cpu = TargetCpu::X64;
    options.runtime_support = false;
    options.stack_trace = false;
    options.debug_info = true;
    let mut fs = VirtualFs::default();

    fs.insert("/app/main.jai", SOURCE.as_bytes());
    let mut c = Compiler::new(options, Arc::new(fs));

    if let Err(error) = c.compile_sources(&[ProgramSource::File("/app/main.jai".into())]) {
        panic!("{}", error.render(&c.src.sources));
    }

    c.collect_debug_types();
    let path = dir.join("debug.obj");

    jaic_cranelift::emit_objects(
        &mut c.out.program.clone(),
        &jaic_native::Options {
            target: Some("x86_64-pc-windows-msvc".parse().unwrap()),
            debug_info: true,
            ..Default::default()
        },
        &path,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    path
}

/// The text of the `ProcIdSym` block for `name` in `llvm-readobj --codeview` output.
fn procedure<'a>(text: &'a str, name: &str) -> &'a str {
    let at = text
        .find(&format!("DisplayName: {name}\n"))
        .unwrap_or_else(|| panic!("no procedure {name}: {text}"));
    let end = text[at..].find("S_PROC_ID_END").expect("procedure end");

    &text[at..at + end]
}

#[test]
fn windows_objects_carry_codeview_sections() {
    let dir = TempDir::new("cranelift-codeview-sections");
    let bytes = std::fs::read(emit(&dir)).unwrap();
    let file = object::File::parse(&*bytes).unwrap();

    for name in [".debug$S", ".debug$T"] {
        let section = file
            .section_by_name(name)
            .unwrap_or_else(|| panic!("no {name}"));
        let data = section.data().unwrap();

        assert_eq!(&data[..4], &[4, 0, 0, 0], "{name} signature");
    }

    assert!(file.section_by_name(".debug_info").is_none());
}

#[test]
fn codeview_describes_procedures_variables_lines_and_types() {
    // Older `llvm-readobj` releases print `S_DEFRANGE_REGISTER_REL_INDIR` as an unknown symbol.
    let Some(readobj) = toolchain::require_pinned_llvm("llvm-readobj") else {
        return;
    };

    let dir = TempDir::new("cranelift-codeview-read");
    let object = emit(&dir);
    let text = checked(
        std::process::Command::new(readobj)
            .arg("--codeview")
            .arg(&object),
    );

    std::fs::write(dir.join("codeview.txt"), &text).unwrap();
    assert!(
        !text.contains("UnknownLeaf") && !text.contains("UnknownSym"),
        "{text}"
    );
    assert!(text.contains("VersionName: jaic (Cranelift)"), "{text}");

    // `helper` returns an `s64` and `main` nothing: each has a procedure type that says so.
    for result in ["__int64 (0x13)", "void (0x3)"] {
        assert!(
            text.contains(&format!("ReturnType: {result}")),
            "no procedure returning {result} in {text}"
        );
    }

    let helper = procedure(&text, "helper");

    for (name, ty) in [
        ("p", "Point"),
        ("xs", "jai::Array_View<s64>"),
        ("mode", "Color"),
        ("total", "__int64"),
        ("doubled", "__int64"),
        ("flags", "Flags"),
    ] {
        assert!(
            helper.contains(&format!("Type: {ty} (0x"))
                && helper.contains(&format!("VarName: {name}\n")),
            "{name}: {ty} in {helper}"
        );
    }

    // Aggregate parameters are found through the pointer they arrive by.
    assert!(helper.contains("S_DEFRANGE_REGISTER_REL_INDIR"), "{helper}");
    assert!(helper.contains("S_DEFRANGE_FRAMEPOINTER_REL"), "{helper}");
    assert!(
        helper.contains("S_BLOCK32"),
        "the loop body is a block: {helper}"
    );
    assert!(helper.contains("LocalFramePtrReg: RBP"), "{helper}");

    // The line table names the source file and the procedure's lines.
    let lines = text
        .split("FunctionLineTable [")
        .skip(1)
        .find(|t| t.trim_start().starts_with("LinkageName: helper"))
        .expect("helper's line table");

    // `C:\\app\\main.jai` on Windows, where the absolute path gets the current drive.
    let file = lines
        .lines()
        .find_map(|l| l.trim().strip_prefix("Filename: "))
        .map(|f| f.rsplit_once(" (").map_or(f, |(name, _)| name))
        .expect("a file name");

    assert!(
        file.replace('\\', "/").ends_with("/app/main.jai"),
        "{lines}"
    );

    for line in [9, 11, 12, 14, 15] {
        assert!(
            lines.contains(&format!("LineNumberStart: {line}\n")),
            "line {line}: {lines}"
        );
    }

    let global = text
        .split("DataSym {")
        .find(|t| t.contains("DisplayName: counter"))
        .expect("the global");

    assert!(global.contains("Type: __int64"), "{global}");

    for udt in [
        "s64",
        "s32",
        "float32",
        "enum_flags u16",
        "Point",
        "jai::Array_View<s64>",
    ] {
        assert!(
            text.contains(&format!("UDTName: {udt}\n")),
            "S_UDT {udt}: {text}"
        );
    }

    assert!(
        text.contains("Name: GREEN") && text.contains("EnumValue: 5"),
        "{text}"
    );
}

#[test]
fn the_codeview_merges_into_a_pdb() {
    if !toolchain::require_all(&["lld-link"]) {
        return;
    }

    let Some(pdbutil) = toolchain::require_pinned_llvm("llvm-pdbutil") else {
        return;
    };

    let dir = TempDir::new("cranelift-codeview-pdb");
    let object = emit(&dir);
    let exe = dir.join("debug.exe");
    let pdb = dir.join("debug.pdb");

    checked(
        toolchain::command("lld-link")
            .args([
                "/debug",
                "/nodefaultlib",
                "/force:unresolved",
                "/entry:main",
            ])
            .args(["/subsystem:console", "/machine:X64"])
            .arg(format!("/out:{}", exe.display()))
            .arg(format!("/pdb:{}", pdb.display()))
            .arg(&object),
    );
    let dump = checked(
        std::process::Command::new(pdbutil)
            .args(["dump", "-symbols", "-types"])
            .arg(&pdb),
    );

    assert!(dump.contains("`helper`"), "{dump}");
    assert!(dump.contains("`jai::Array_View<s64>`"), "{dump}");
}
