//! Ours: the `CodeView` records of a compiled program, written through the assembly-text sink,
//! assembled by `clang --target=<windows triple>`, and read back by `llvm-readobj --codeview`
//! and (after `lld-link`) `llvm-pdbutil`; x86-64 and arm64 differ in machine, frame register and
//! the range records of frame-relative variables.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use jaic::ir::Program;
use jaic::sema::{Compiler, Options, ProgramSource, VirtualFs};
use jaic::target::{TargetCpu, TargetOs};
use jaic_codeview::{CodeView, Symbol};
use jaic_dwarf::{FuncDebug, SrcLoc, first_line};
use jaic_object::text::AsmSink;
use jaic_object::{Binding, Format, Machine, ObjectSink, ObjectSpec, SectionKind, SymId, SymKind};
use object::{Object as _, ObjectSection as _};
use test_support::TempDir;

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

/// The size of every function's made-up code.
const CODE: u32 = 64;

/// Where a variable `i` of a function lives: below the frame pointer.
fn frame_offset(i: usize) -> i64 {
    -8 * (i as i64 + 1)
}

fn program() -> Program {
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
    c.out.program.clone()
}

/// A record for function `index`: three code ranges at consecutive lines, and every variable
/// in a frame slot, parameters through the pointer they arrive by.
fn record(program: &Program, index: usize) -> Option<FuncDebug> {
    let func = program.funcs[index].as_ref()?;
    let debug = func.debug.as_deref()?;
    let first = first_line(func).unwrap_or(debug.line);
    // The middle range is in the innermost scope, so it becomes a block.
    let inner = debug.scopes.len().saturating_sub(1) as u32;
    let loc = |line: u32, scope: u32| SrcLoc {
        file: func.source_file,
        line,
        col: 1,
        scope,
    };

    Some(FuncDebug {
        index,
        name: debug.name.clone(),
        first_line: Some(first),
        locs: vec![loc(first, 0), loc(first + 1, inner), loc(first + 2, 0)],
        ranges: vec![(0, 16, 0), (16, 40, 1), (40, CODE, 2)],
        vars: debug
            .vars
            .iter()
            .enumerate()
            .map(|(i, v)| Some((frame_offset(i), v.arg > 0)))
            .collect(),
        size: CODE,
        frame_size: 32,
        frame_local: None,
    })
}

/// A tool of the pinned LLVM; a missing one fails the test with what to install.
fn tool(name: &str) -> PathBuf {
    jacket_config::llvm::tool(name).unwrap_or_else(|e| panic!("{e}"))
}

fn run(command: &mut Command) -> String {
    let out = command.output().expect("the command starts");

    assert!(
        out.status.success(),
        "{command:?}\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The program's `CodeView` through `AsmSink`, assembled for `machine`: the object's path.
fn assemble(dir: &TempDir, machine: Machine) -> PathBuf {
    assemble_named(dir, machine, |_, name| name)
}

/// `assemble`, with each function's record named by `name(index, source_name)`: a polymorphic
/// instance reaches the writer under its display name, the source name and its instance key.
fn assemble_named(
    dir: &TempDir,
    machine: Machine,
    name: impl Fn(usize, String) -> String,
) -> PathBuf {
    let program = program();
    let mut sink = AsmSink::new(ObjectSpec {
        format: Format::Coff,
        machine,
        macos_min: None,
        function_sections: false,
    });
    let text = sink.section(SectionKind::Text, 16);
    let mut writer = CodeView::new(machine, "jaic (test)");

    for index in 0..program.funcs.len() {
        let Some(mut record) = record(&program, index) else {
            continue;
        };

        record.name = name(index, std::mem::take(&mut record.name));
        let sym = sink.symbol(&format!("fn{index}"), Binding::Global, SymKind::Func);
        let at = sink.raw(text, &format!(".fill {CODE}, 1, 0xcc\n")).unwrap();

        sink.define(sym, text, at, u64::from(CODE));
        writer.function(sym, true, record);
    }

    let data = sink.section(SectionKind::Data, 8);
    let mut globals: Vec<Option<SymId>> = vec![None; program.globals.len()];

    for g in &program.debug_globals {
        let sym = sink.symbol(&format!("g{}", g.global.0), Binding::Global, SymKind::Data);
        let at = sink.append(data, &[0; 8], 8);

        sink.define(sym, data, at, 8);
        globals[g.global.0 as usize] = Some(sym);
    }

    writer
        .finish(
            &program,
            &|id| {
                globals
                    .get(id.0 as usize)
                    .copied()
                    .flatten()
                    .map(|sym| Symbol {
                        sym,
                        external: true,
                    })
            },
            &mut sink,
        )
        .unwrap();

    let triple = match machine {
        Machine::A64 => "aarch64-pc-windows-msvc",
        _ => "x86_64-pc-windows-msvc",
    };
    let (s, o) = (dir.join("a.s"), dir.join(format!("{triple}.obj")));

    std::fs::write(&s, sink.text()).unwrap();
    run(Command::new(tool("clang"))
        .arg(format!("--target={triple}"))
        .arg("-c")
        .arg(&s)
        .arg("-o")
        .arg(&o));
    o
}

fn readobj(object: &Path) -> String {
    run(Command::new(tool("llvm-readobj"))
        .arg("--codeview")
        .arg(object))
}

/// The text of the `ProcIdSym` block for `name` in `llvm-readobj --codeview` output.
fn procedure<'a>(text: &'a str, name: &str) -> &'a str {
    let at = text
        .find(&format!("DisplayName: {name}\n"))
        .unwrap_or_else(|| panic!("no procedure {name}: {text}"));
    let end = text[at..].find("S_PROC_ID_END").expect("procedure end");

    &text[at..at + end]
}

/// What both machines write the same way.
fn check_common(text: &str) {
    assert!(
        !text.contains("UnknownLeaf") && !text.contains("UnknownSym"),
        "{text}"
    );
    assert!(text.contains("VersionName: jaic (test)"), "{text}");

    let helper = procedure(text, "helper");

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

    assert!(helper.contains("S_DEFRANGE_REGISTER_REL_INDIR"), "{helper}");
    assert!(
        helper.contains("S_BLOCK32"),
        "the loop body is a block: {helper}"
    );

    let lines = text
        .split("FunctionLineTable [")
        .skip(1)
        .find(|t| t.trim_start().starts_with("LinkageName: fn"))
        .expect("a line table");

    assert!(
        lines.contains("LineNumberStart:"),
        "line rows are written: {lines}"
    );

    let global = text
        .split("DataSym {")
        .find(|t| t.contains("DisplayName: counter"))
        .expect("the global");

    assert!(global.contains("Type: __int64"), "{global}");

    for udt in ["s64", "s32", "float32", "Point", "jai::Array_View<s64>"] {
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
fn x64_records_are_read_by_llvm_readobj() {
    let dir = TempDir::new("codeview-x64");
    let object = assemble(&dir, Machine::X64);
    let text = readobj(&object);

    check_common(&text);
    assert!(text.contains("Machine: X64 (0xD0)"), "{text}");

    let helper = procedure(&text, "helper");

    assert!(helper.contains("LocalFramePtrReg: RBP"), "{helper}");
    assert!(helper.contains("S_DEFRANGE_FRAMEPOINTER_REL"), "{helper}");
    assert!(helper.contains("Offset: -8\n"), "{helper}");
    assert!(helper.contains("BaseRegister: RBP"), "{helper}");
}

#[test]
fn arm64_variables_are_relative_to_the_frame_pointer_register() {
    let dir = TempDir::new("codeview-a64");
    let object = assemble(&dir, Machine::A64);
    let text = readobj(&object);

    check_common(&text);
    assert!(text.contains("Machine: ARM64 (0xF6)"), "{text}");

    let helper = procedure(&text, "helper");

    // No `rbp`: each range names `x29` (`ARM64_FP`) and the offset from it.
    assert!(!helper.contains("RBP"), "{helper}");
    assert!(
        !helper.contains("S_DEFRANGE_FRAMEPOINTER_REL"),
        "arm64 has no frame-pointer-relative record: {helper}"
    );
    assert!(
        helper.contains("Kind: S_DEFRANGE_REGISTER_REL (0x1145)"),
        "{helper}"
    );
    assert!(helper.contains("BaseRegister: ARM64_FP (0x4F)"), "{helper}");
    assert!(helper.contains("BasePointerOffset: -8\n"), "{helper}");
    assert!(helper.contains("BasePointerOffset: -16\n"), "{helper}");
}

#[test]
fn the_records_merge_into_a_pdb() {
    for (machine, link) in [(Machine::X64, "X64"), (Machine::A64, "ARM64")] {
        let dir = TempDir::new(&format!("codeview-pdb-{link}"));
        let object = assemble(&dir, machine);
        let (exe, pdb) = (dir.join("debug.exe"), dir.join("debug.pdb"));

        run(Command::new(tool("lld-link"))
            .args(["/debug", "/nodefaultlib", "/force:unresolved", "/entry:fn0"])
            .args(["/subsystem:console", &format!("/machine:{link}")])
            .arg(format!("/out:{}", exe.display()))
            .arg(format!("/pdb:{}", pdb.display()))
            .arg(&object));
        let dump = run(Command::new(tool("llvm-pdbutil"))
            .args(["dump", "-symbols", "-types"])
            .arg(&pdb));

        assert!(dump.contains("`helper`"), "{link}: {dump}");
        assert!(dump.contains("`jai::Array_View<s64>`"), "{link}: {dump}");
    }
}

#[test]
fn a_polymorphic_instance_is_named_with_its_instance_key() {
    // `fwd#key` is the name the build gives the instance; a Windows executable keeps only the
    // procedure name of its `.pdb`, so the key has to be in it.
    let dir = TempDir::new("codeview-instance-key");
    let object = assemble_named(&dir, Machine::X64, |_, name| {
        if name == "helper" {
            format!("{name}#4242")
        } else {
            name
        }
    });
    let text = readobj(&object);

    assert!(text.contains("DisplayName: helper#4242\n"), "{text}");
    assert!(text.contains("DisplayName: main\n"), "{text}");
}

#[test]
fn the_sections_carry_the_signature() {
    let dir = TempDir::new("codeview-sections");
    let bytes = std::fs::read(assemble(&dir, Machine::X64)).unwrap();
    let file = object::File::parse(&*bytes).unwrap();

    for name in [".debug$S", ".debug$T"] {
        let data = file.section_by_name(name).unwrap().data().unwrap();

        assert_eq!(&data[..4], &[4, 0, 0, 0], "{name} signature");
    }
}
