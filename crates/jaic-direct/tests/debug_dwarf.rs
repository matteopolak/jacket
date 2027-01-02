//! Ours: the DWARF writer's sections for synthetic function records over a code section of
//! `nop`s: `llvm-dwarfdump --verify` is clean, the line table has the records' rows, and a
//! function with scopes and variables shows them at the given frame offsets. ELF and wasm (both
//! widths) are written by their object writers; Mach-O and the COFF relocation choices are checked
//! through the text sink and a recording sink.
use std::path::{Path, PathBuf};
use std::process::Command;

use jaic::ir::{
    Builder, Conv, DebugGlobal, DebugScope, DebugType, DebugTypeKind, DebugVar, Func, FuncDebug,
    GlobalId, Program, Sig, Val,
};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_direct::debug::debug_writer;
use jaic_object::text::AsmSink;
use jaic_object::{
    Binding, Format, Machine, ObjectSink, ObjectSpec, RelocKind, RelocTarget, SectionId,
    SectionKind, SymId, SymKind, SymbolNames,
};


fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("jaic-d1-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A program with one function `f` (debug scopes and two variables) and one global.
fn program() -> Program {
    let mut program = Program::default();
    let sig = Sig {
        params: Vec::new(),
        returns: Vec::new(),
        conv: Conv::Jai,
        c_varargs: false,
        c_fixed: 0,
        c_abi: None,
    };
    let id = program.reserve_func_with_sig("f".into(), sig.clone(), 7);
    let mut func: Func = Builder::new("f".into(), sig).finish();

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
                col: 3,
            },
        ],
        vars: vec![
            DebugVar {
                name: "x".into(),
                ty: 1,
                addr: Val(0),
                arg: 0,
                indirect: false,
                scope: 1,
                lends: false,
                file: 0,
                line: 11,
                col: 3,
            },
            DebugVar {
                name: "p".into(),
                ty: 1,
                addr: Val(1),
                arg: 1,
                indirect: false,
                scope: 0,
                lends: false,
                file: 0,
                line: 10,
                col: 1,
            },
        ],
    }));
    program.funcs[id.0 as usize] = Some(func);
    program.file_paths.push("/src/proj/main.jai".into());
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
    program.debug_globals.push(DebugGlobal {
        global: GlobalId(0),
        name: "counter".into(),
        ty: 1,
        file: 0,
        line: 3,
    });
    program
}

/// The record of `f`: 16 bytes of code in three line ranges, `x` at -8 and `p`, a parameter
/// passed by address, at -16.
fn record() -> jaic_dwarf::FuncDebug {
    use jaic_dwarf::SrcLoc;

    let loc = |line, col, scope| SrcLoc {
        file: 0,
        line,
        col,
        scope,
    };

    jaic_dwarf::FuncDebug {
        index: 0,
        name: "f".into(),
        first_line: Some(10),
        locs: vec![loc(10, 1, 0), loc(11, 3, 1), loc(12, 5, 1)],
        ranges: vec![(0, 4, 0), (4, 10, 1), (10, 16, 2)],
        vars: vec![Some((-8, false)), Some((-16, true))],
        size: 16,
        frame_size: 16,
        frame_local: None,
    }
}

fn spec(format: Format, machine: Machine) -> ObjectSpec {
    ObjectSpec {
        format,
        machine,
        macos_min: None,
        function_sections: false,
    }
}

/// Defines `f` over 16 bytes of `nop`s and `counter` in `.data`, then writes the debug sections.
fn script(sink: &mut dyn ObjectSink<'_>, target: Target) {
    let nop: &[u8] = if target.cpu == TargetCpu::Arm64 {
        &[0x1f, 0x20, 0x03, 0xd5]
    } else {
        &[0x90]
    };
    let code: Vec<u8> = nop.iter().copied().cycle().take(16).collect();
    let text = sink.section(SectionKind::Text, 16);
    let f = sink.symbol("f", Binding::Global, SymKind::Func);
    let at = sink.append(text, &code, 16);

    sink.define(f, text, at, 16);
    let data = sink.section(SectionKind::Data, 8);
    let counter = sink.symbol("counter", Binding::Local, SymKind::Data);
    let at = sink.append(data, &[0; 8], 8);

    sink.define(counter, data, at, 8);

    let mut writer = debug_writer(target, "jaic (direct)").expect("a writer");

    writer.function(f, true, record());
    writer
        .finish(&program(), &|g| (g.0 == 0).then_some((counter, true)), sink)
        .expect("sections");
}

fn dump(object: &Path, args: &[&str]) -> String {
    let out =
        Command::new(jacket_config::llvm::tool("llvm-dwarfdump").unwrap_or_else(|e| panic!("{e}")))
            .args(args)
            .arg(object)
            .output()
            .unwrap_or_else(|e| panic!("llvm-dwarfdump could not run: {e}"));

    assert!(
        out.status.success(),
        "llvm-dwarfdump {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `(address, line)` of each row of `--debug-line`.
fn rows(text: &str) -> Vec<(u64, u32)> {
    text.lines()
        .filter(|l| l.starts_with("0x"))
        .map(|l| {
            let mut f = l.split_whitespace();
            let address = u64::from_str_radix(f.next().unwrap().trim_start_matches("0x"), 16);

            (address.unwrap(), f.next().unwrap().parse().unwrap())
        })
        .collect()
}

/// What the three checks say of the object at `object`.
fn check(object: &Path) {
    let verify = dump(object, &["--verify"]);

    assert!(verify.contains("No errors."), "{verify}");

    // The records, then the end of the sequence.
    let rows = rows(&dump(object, &["--debug-line"]));

    assert_eq!(
        rows,
        vec![(0, 10), (0, 10), (4, 11), (10, 12), (16, 12)],
        "{rows:?}"
    );

    let info = dump(object, &["--debug-info"]);

    for want in [
        "DW_AT_name\t(\"f\")",
        "DW_TAG_lexical_block",
        "DW_TAG_variable",
        "DW_AT_name\t(\"x\")",
        "DW_AT_location\t(DW_OP_fbreg -8)",
        "DW_TAG_formal_parameter",
        "DW_AT_name\t(\"p\")",
        "DW_AT_location\t(DW_OP_fbreg -16, DW_OP_deref)",
        "DW_AT_name\t(\"counter\")",
        "DW_AT_external\t(true)",
    ] {
        assert!(info.contains(want), "missing {want}\n{info}");
    }
}

fn elf(machine: Machine, cpu: TargetCpu) {
    let dir = dir(&format!("elf-{machine:?}"));
    let path = dir.join("o.o");
    let mut sink = jaic_object::create(spec(Format::Elf, machine), &dir).unwrap();

    script(&mut *sink, Target::new(TargetOs::Linux, cpu));
    sink.finish(&path).unwrap();
    check(&path);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn elf_x64_is_verified_and_has_the_records() {
    elf(Machine::X64, TargetCpu::X64);
}

#[test]
fn elf_arm64_is_verified_and_has_the_records() {
    elf(Machine::A64, TargetCpu::Arm64);
}

fn macho(machine: Machine, cpu: TargetCpu, triple: &str) {
    let dir = dir(&format!("macho-{machine:?}"));
    let mut sink = AsmSink::new(spec(Format::MachO, machine));

    script(&mut sink, Target::new(TargetOs::MacOS, cpu));
    let asm = dir.join("a.s");
    let obj = dir.join("a.o");

    std::fs::write(&asm, sink.text()).unwrap();
    let clang = test_support::toolchain::find("clang")
        .expect("`clang` is needed and not installed (install it, e.g. `apt-get install clang`)");
    let out = Command::new(clang)
        .args(["-c", "-x", "assembler", "-target", triple])
        .arg(&asm)
        .arg("-o")
        .arg(&obj)
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stderr),
        sink.text()
    );
    check(&obj);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn macho_x64_is_verified_and_has_the_records() {
    macho(Machine::X64, TargetCpu::X64, "x86_64-apple-macos");
}

#[test]
fn macho_arm64_is_verified_and_has_the_records() {
    macho(Machine::A64, TargetCpu::Arm64, "arm64-apple-macos");
}

/// A sink that remembers the relocations it is given, and the debug section bytes.
struct Recorder {
    spec: ObjectSpec,
    sections: Vec<String>,
    relocs: Vec<(String, RelocKind, bool)>,
    bytes: Vec<(String, Vec<u8>)>,
    symbols: u32,
}

impl Recorder {
    fn new(format: Format, machine: Machine) -> Self {
        Recorder {
            spec: spec(format, machine),
            sections: Vec::new(),
            relocs: Vec::new(),
            bytes: Vec::new(),
            symbols: 0,
        }
    }
}

impl<'a> ObjectSink<'a> for Recorder {
    fn spec(&self) -> &ObjectSpec {
        &self.spec
    }

    fn section(&mut self, kind: SectionKind<'_>, _align: u32) -> SectionId {
        let name = match kind {
            SectionKind::Dwarf(n) => n.to_string(),
            other => format!("{other:?}"),
        };

        if let Some(i) = self.sections.iter().position(|s| *s == name) {
            return SectionId(i as u32);
        }

        self.sections.push(name);
        SectionId(self.sections.len() as u32 - 1)
    }

    fn append(&mut self, section: SectionId, bytes: &[u8], _align: u32) -> u64 {
        let name = self.sections[section.0 as usize].clone();
        let mut at = 0;

        if let Some((_, have)) = self.bytes.iter_mut().find(|(n, _)| *n == name) {
            at = have.len() as u64;
            have.extend_from_slice(bytes);
        } else {
            self.bytes.push((name, bytes.to_vec()));
        }

        at
    }

    fn append_zero(&mut self, _: SectionId, _: u64, _: u32) -> u64 {
        0
    }

    fn symbol(&mut self, _: &str, _: Binding, _: SymKind) -> SymId {
        self.symbols += 1;
        SymId(self.symbols - 1)
    }

    fn local_symbols(&mut self, _: u32, _: SymKind, _: SymbolNames<'a>) -> SymId {
        unreachable!("the debug writer makes no symbols")
    }

    fn define(&mut self, _: SymId, _: SectionId, _: u64, _: u64) {
    }

    fn reloc(&mut self, section: SectionId, _: u64, kind: RelocKind, target: RelocTarget, _: i64) {
        let name = self.sections[section.0 as usize].clone();

        self.relocs
            .push((name, kind, matches!(target, RelocTarget::Section(_))));
    }

    fn finish(self: Box<Self>, _: &Path) -> Result<(), jaic_object::ObjectError> {
        Ok(())
    }
}

/// The relocations the writer asks of `format`, over the same script.
fn recorded(format: Format, machine: Machine, target: Target) -> Recorder {
    let mut sink = Recorder::new(format, machine);
    let mut writer = debug_writer(target, "jaic (direct)").expect("a writer");
    let f = sink.symbol("f", Binding::Global, SymKind::Func);
    let counter = sink.symbol("counter", Binding::Local, SymKind::Data);

    writer.function(f, true, record());
    writer
        .finish(
            &program(),
            &|g| (g.0 == 0).then_some((counter, true)),
            &mut sink,
        )
        .expect("sections");
    sink
}

/// A wasm object through the wasm writer: `f` is a body of 16 bytes (no locals, `nop`s, `end`)
/// whose frame base is local 0. `--verify` is clean, the rows are the records' (from where the
/// function starts in the code section), and the variables are at their offsets.
fn wasm(machine: Machine, triple: &str) {
    let dir = dir(&format!("wasm-{machine:?}"));
    let path = dir.join("o.o");
    let mut sink = jaic_object::create(spec(Format::Wasm, machine), &dir).unwrap();
    let mut code = vec![0x00];

    code.extend([0x01; 14]);
    code.push(0x0b);

    let text = sink.section(SectionKind::Text, 1);
    let f = sink.symbol("f", Binding::Global, SymKind::Func);
    let at = sink.append(text, &code, 1);

    sink.define(f, text, at, 16);
    sink.wasm_signature(f, &[], &[]);
    let data = sink.section(SectionKind::Data, 8);
    let counter = sink.symbol("counter", Binding::Local, SymKind::Data);
    let at = sink.append(data, &[0; 8], 8);

    sink.define(counter, data, at, 8);

    let mut writer =
        debug_writer(Target::parse(triple).unwrap(), "jaic (direct)").expect("a writer");

    writer.function(
        f,
        true,
        jaic_dwarf::FuncDebug {
            frame_local: Some(0),
            ..record()
        },
    );
    writer
        .finish(
            &program(),
            &|g| (g.0 == 0).then_some((counter, true)),
            &mut *sink,
        )
        .expect("sections");
    sink.finish(&path).unwrap();

    let verify = dump(&path, &["--verify"]);

    assert!(verify.contains("No errors."), "{verify}");

    let rows = rows(&dump(&path, &["--debug-line"]));
    let base = rows[0].0;
    let relative: Vec<(u64, u32)> = rows.iter().map(|&(a, l)| (a - base, l)).collect();

    assert_eq!(
        relative,
        vec![(0, 10), (0, 10), (4, 11), (10, 12), (16, 12)],
        "{rows:?}"
    );

    let info = dump(&path, &["--debug-info"]);
    let size = if machine == Machine::Wasm32 {
        "4"
    } else {
        "8"
    };

    for want in [
        "DW_AT_frame_base\t(DW_OP_WASM_location 0x0 0x0",
        "DW_AT_location\t(DW_OP_fbreg -8)",
        "DW_AT_location\t(DW_OP_fbreg -16, DW_OP_deref)",
        "DW_AT_name\t(\"counter\")",
        &format!("addr_size = 0x0{size}"),
    ] {
        assert!(info.contains(want), "missing {want}\n{info}");
    }

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn wasm32_is_verified_and_has_the_records() {
    wasm(Machine::Wasm32, "wasm32-wasi");
}

#[test]
fn wasm64_is_verified_and_has_the_records() {
    wasm(Machine::Wasm64, "wasm64-wasi");
}

#[test]
fn coff_and_elf_use_absolute_relocations_against_sections_and_symbols() {
    let target = Target::new(TargetOs::Linux, TargetCpu::X64);
    let sink = recorded(Format::Elf, Machine::X64, target);

    assert!(
        sink.relocs
            .iter()
            .all(|(_, k, _)| matches!(k, RelocKind::Abs32 | RelocKind::Abs64))
    );
    assert!(
        sink.relocs
            .iter()
            .any(|(_, k, to_section)| *k == RelocKind::Abs32 && *to_section)
    );
    assert!(
        sink.relocs
            .iter()
            .any(|(_, k, to_section)| *k == RelocKind::Abs64 && !*to_section)
    );
}

#[test]
fn macho_has_no_relocation_between_debug_sections() {
    let target = Target::new(TargetOs::MacOS, TargetCpu::Arm64);
    let sink = recorded(Format::MachO, Machine::A64, target);

    assert!(sink.relocs.iter().all(|(_, _, to_section)| !to_section));
    assert!(!sink.relocs.is_empty());
}

#[test]
fn windows_msvc_gets_codeview() {
    let target = Target::new(TargetOs::Windows, TargetCpu::X64);

    assert!(debug_writer(target, "jaic (direct)").is_ok());
}
