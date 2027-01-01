//! Ours: `-backend direct`'s Windows x64 and macOS x86-64 objects, read back on a host where
//! neither runs (`crates/jaic-direct/src/lib.rs`, "Windows and macOS objects").
//!
//! Every corpus program is built for the target, and its object is checked:
//!
//! - llvm-objdump decodes every instruction;
//! - every relocation kind is one the format's linker takes for that section;
//! - the sections are the format's (`.pdata`/`.xdata`, `__compact_unwind`);
//! - the object links: with `lld-link` against an import library made from its undefined symbols
//!   (no Windows SDK here), whose thunks every imported function gets, or with `ld64.lld`
//!   (undefined symbols looked up dynamically: no macOS SDK);
//! - every function has unwind information, and it describes the function's own prologue, as
//!   llvm-objdump decodes the prologue.
//!
//! On a real machine, `tools/dev/direct_handover.sh` runs what cannot run here.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::TempDir;

use super::{corpus_cases, jaic};

const TOOLS: [&str; 7] = [
    "clang",
    "llvm-objdump",
    "llvm-readobj",
    "llvm-nm",
    "llvm-dlltool",
    "lld-link",
    "ld64.lld",
];

/// A linker stand-in that keeps the objects it is given (`KEEP`) and writes an empty program: the
/// link itself is done by the test, with tools that need no SDK.
const KEEP_LINKER: &str = "#!/bin/sh\n\
    for a in \"$@\"; do\n\
      case \"$a\" in *.o|*.obj) cp \"$a\" \"$KEEP/\" ;; *[/-][Oo][Uu][Tt]:*) : >\"${a#*:}\" ;; esac\n\
      if [ \"$last\" = -o ]; then : >\"$a\"; fi\n\
      last=$a\n\
    done\n";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Coff,
    MachO,
}

/// The tool `name` of the pinned LLVM, or on `PATH`. A missing one fails the test with the
/// install command.
fn pinned(name: &str) -> PathBuf {
    test_support::toolchain::llvm_tool(name).unwrap_or_else(|e| panic!("{e}"))
}

fn tool(name: &str, args: &[&std::ffi::OsStr]) -> String {
    let out = Command::new(pinned(name))
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{name}: {e}"));

    assert!(
        out.status.success(),
        "{name} {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn script(dir: &Path, name: &str, text: &str) -> PathBuf {
    let path = dir.join(name);

    test_support::program::write(&path, text);
    path
}

/// Builds `source` for `triple` with `-backend direct` and returns the object the link was given.
fn object(dir: &Path, source: &Path, id: &str, triple: &str) -> Result<PathBuf, String> {
    let keep = dir.join(format!("{id}-kept"));
    // Apart from the kept objects: the link's own object is beside the executable.
    let out = dir.join(format!("{id}-out"));

    std::fs::create_dir_all(&keep).unwrap();
    std::fs::create_dir_all(&out).unwrap();

    let out = jaic!()
        .env("KEEP", &keep)
        .args(["-backend", "direct", "-target", triple, "-linker"])
        .arg(dir.join("keep-linker.sh"))
        .arg("-exe")
        .arg(out.join(id))
        .arg(source)
        .current_dir(source.parent().unwrap())
        .output()
        .unwrap();

    if !out.status.success() {
        return Err(format!("{id}: {}", String::from_utf8_lossy(&out.stderr)));
    }

    let objects: Vec<PathBuf> = std::fs::read_dir(&keep)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "o" || e == "obj"))
        .collect();

    match objects.as_slice() {
        [one] => Ok(one.clone()),
        other => Err(format!("{id}: the link was given {other:?}")),
    }
}

/// Each relocation as `(section, kind, symbol)`.
fn relocations(object: &Path) -> Vec<(String, String, String)> {
    let text = tool("llvm-objdump", &["-r".as_ref(), object.as_os_str()]);
    let mut section = String::new();
    let mut out = Vec::new();

    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("RELOCATION RECORDS FOR [") {
            section = rest.trim_end_matches("]:").to_string();
            continue;
        }

        let fields: Vec<&str> = line.split_whitespace().collect();

        if fields.len() >= 3 && u64::from_str_radix(fields[0], 16).is_ok() {
            let symbol = fields[2].split(['+', '-']).next().unwrap().to_string();

            out.push((section.clone(), fields[1].to_string(), symbol));
        }
    }

    out
}

fn undefined(object: &Path) -> Vec<String> {
    let mut names: Vec<String> = tool("llvm-nm", &["-u".as_ref(), object.as_os_str()])
        .lines()
        .filter_map(|l| l.split_whitespace().last().map(str::to_string))
        .collect();

    names.sort();
    names.dedup();
    names
}

fn sections(object: &Path) -> Vec<String> {
    tool("llvm-readobj", &["--sections".as_ref(), object.as_os_str()])
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Name: "))
        .map(|n| n.split(" (").next().unwrap().to_string())
        .collect()
}

/// The relocation kinds a linker takes in each section of the product.
fn kind_allowed(format: Format, section: &str, kind: &str) -> bool {
    match format {
        Format::Coff => match section {
            ".text" => kind == "IMAGE_REL_AMD64_REL32",
            ".pdata" => kind == "IMAGE_REL_AMD64_ADDR32NB",
            ".xdata" => false,
            s if s.starts_with(".debug") => {
                matches!(kind, "IMAGE_REL_AMD64_SECREL" | "IMAGE_REL_AMD64_SECTION")
            }
            _ => matches!(kind, "IMAGE_REL_AMD64_ADDR64" | "IMAGE_REL_AMD64_ADDR32NB"),
        },
        Format::MachO => match section {
            "__text" => matches!(
                kind,
                "X86_64_RELOC_BRANCH"
                    | "X86_64_RELOC_SIGNED"
                    | "X86_64_RELOC_SIGNED_1"
                    | "X86_64_RELOC_SIGNED_2"
                    | "X86_64_RELOC_SIGNED_4"
                    | "X86_64_RELOC_GOT_LOAD"
            ),
            _ => matches!(kind, "X86_64_RELOC_UNSIGNED" | "X86_64_RELOC_SUBTRACTOR"),
        },
    }
}

/// The object read back: every byte of code decodes, every relocation is a kind its linker takes,
/// and the sections are the format's.
fn reads_back(format: Format, id: &str, object: &Path) {
    let disassembly = tool(
        "llvm-objdump",
        &[
            "-d".as_ref(),
            "--no-show-raw-insn".as_ref(),
            object.as_os_str(),
        ],
    );

    assert!(
        !disassembly.contains("<unknown>") && !disassembly.contains("(bad)"),
        "{id}: llvm-objdump cannot decode some bytes of {}",
        object.display()
    );

    for (section, kind, symbol) in &relocations(object) {
        assert!(
            kind_allowed(format, section, kind),
            "{id}: a {kind} relocation in {section} (to {symbol})"
        );
    }

    let names = sections(object);
    let wanted: &[&str] = match format {
        Format::Coff => &[".text", ".pdata", ".xdata"],
        Format::MachO => &["__text", "__compact_unwind"],
    };

    for name in wanted {
        assert!(
            names.iter().any(|n| n == name),
            "{id}: no {name} in {names:?}"
        );
    }
}

/// The instructions of a linked image by address: `(address, mnemonic, operands, next address)`.
fn decoded(image: &Path) -> Vec<(u64, String, String, u64)> {
    let text = tool(
        "llvm-objdump",
        &[
            "-d".as_ref(),
            "--no-show-raw-insn".as_ref(),
            image.as_os_str(),
        ],
    );
    let mut out: Vec<(u64, String, String, u64)> = Vec::new();

    for line in text.lines() {
        let Some((address, rest)) = line.trim().split_once(':') else {
            continue;
        };
        let Ok(address) = u64::from_str_radix(address, 16) else {
            continue;
        };
        let rest = rest.split('#').next().unwrap().trim();
        let (mnemonic, operands) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));

        if let Some(last) = out.last_mut() {
            last.3 = address;
        }

        out.push((
            address,
            mnemonic.to_string(),
            operands.trim().to_string(),
            address,
        ));
    }

    out
}

/// The Microsoft x64 unwind code a prologue's instruction makes, as llvm-readobj names it
/// (`Some(None)`: none, for the `sub rsp, 0` a frame of no bytes keeps), or `None` for an
/// instruction a prologue must not have.
fn unwind_code(mnemonic: &str, operands: &str) -> Option<Option<String>> {
    let register = |r: &str| r.trim_start_matches('%').to_ascii_uppercase();

    match (mnemonic, operands.split_once(", ")) {
        ("pushq", None) => Some(Some(format!("PUSH_NONVOL reg={}", register(operands)))),
        ("movq", Some(("%rsp", "%rbp"))) => Some(Some("SET_FPREG reg=RBP, offset=0x0".into())),
        ("subq", Some((amount, "%rsp"))) => {
            let size = u64::from_str_radix(amount.trim_start_matches("$0x"), 16).ok()?;
            let kind = if size <= 128 {
                "ALLOC_SMALL"
            } else {
                "ALLOC_LARGE"
            };

            Some((size > 0).then(|| format!("{kind} size={size}")))
        }
        _ => None,
    }
}

/// Links the COFF `object` with `lld-link` against an import library of its undefined symbols,
/// and checks the image: an import thunk for every imported function, and for every function a
/// `RUNTIME_FUNCTION` whose codes are its prologue.
fn coff_links(dir: &Path, id: &str, object: &Path) {
    let names = undefined(object);
    let mut def = String::from("LIBRARY api.dll\nEXPORTS\n");

    for name in &names {
        match name.strip_prefix("__imp_") {
            Some(data) => def.push_str(&format!("{data} DATA\n")),
            None => def.push_str(&format!("{name}\n")),
        }
    }

    let def_path = dir.join(format!("{id}.def"));
    let lib = dir.join(format!("{id}-api.lib"));
    let image = dir.join(format!("{id}.exe"));

    std::fs::write(&def_path, def).unwrap();
    tool(
        "llvm-dlltool",
        &[
            "-m".as_ref(),
            "i386:x86-64".as_ref(),
            "-d".as_ref(),
            def_path.as_os_str(),
            "-l".as_ref(),
            lib.as_os_str(),
        ],
    );
    tool(
        "lld-link",
        &[
            "/nologo".as_ref(),
            "/entry:main".as_ref(),
            "/subsystem:console".as_ref(),
            "/nodefaultlib".as_ref(),
            format!("/out:{}", image.display()).as_ref(),
            object.as_os_str(),
            lib.as_os_str(),
        ],
    );

    let imports = tool(
        "llvm-readobj",
        &["--coff-imports".as_ref(), image.as_os_str()],
    );
    let functions = names.iter().filter(|n| !n.starts_with("__imp_"));

    for name in names.iter().map(|n| n.trim_start_matches("__imp_")) {
        assert!(
            imports.contains(&format!("Symbol: {name} ")),
            "{id}: {name} is not imported: {imports}"
        );
    }

    let code = decoded(&image);
    let thunks = code
        .iter()
        .filter(|(_, m, o, _)| m == "jmpq" && o.starts_with('*') && o.ends_with("(%rip)"))
        .count();

    assert_eq!(
        thunks,
        functions.count(),
        "{id}: one import thunk for each imported function"
    );

    let by_address: BTreeMap<u64, usize> = code.iter().enumerate().map(|(i, c)| (c.0, i)).collect();
    let unwind = tool("llvm-readobj", &["--unwind".as_ref(), image.as_os_str()]);
    let mut entries = 0;

    for entry in unwind.split("RuntimeFunction {").skip(1) {
        entries += 1;

        let field = |name: &str| {
            entry
                .lines()
                .find_map(|l| l.trim().strip_prefix(name))
                .unwrap_or_else(|| panic!("{id}: no {name} in {entry}"))
                .trim()
                .to_string()
        };
        let start = u64::from_str_radix(
            field("StartAddress:")
                .trim_matches(['(', ')'])
                .trim_start_matches("0x"),
            16,
        )
        .unwrap();
        let prolog: u64 = field("PrologSize:").parse().unwrap();
        let codes: Vec<String> = entry
            .lines()
            .filter_map(|l| {
                let (offset, code) = l.trim().split_once(": ")?;

                offset
                    .starts_with("0x")
                    .then(|| format!("{offset}: {code}"))
            })
            .collect();
        let mut expected = Vec::new();
        let mut i = *by_address.get(&start).unwrap_or_else(|| {
            panic!("{id}: a RUNTIME_FUNCTION at {start:#x} starts no instruction")
        });

        while let Some((address, mnemonic, operands, next)) = code.get(i) {
            if address - start >= prolog {
                break;
            }

            let made = unwind_code(mnemonic, operands).unwrap_or_else(|| {
                panic!("{id}: `{mnemonic} {operands}` at {address:#x} in a prologue")
            });

            if let Some(made) = made {
                expected.push(format!("0x{:02X}: {made}", next - start));
            }

            i += 1;
        }

        expected.reverse();
        assert_eq!(
            codes, expected,
            "{id}: the unwind codes of the function at {start:#x} are not its prologue"
        );
    }

    let functions = tool("llvm-nm", &["--defined-only".as_ref(), object.as_os_str()])
        .lines()
        .filter(|l| matches!(l.split_whitespace().nth(1), Some("t" | "T")))
        .count();

    assert_eq!(
        entries, functions,
        "{id}: one RUNTIME_FUNCTION per function"
    );
}

/// Links the Mach-O `object` with `ld64.lld`, and checks every function's compact unwind entry:
/// an `rbp` frame with nothing else saved, over a prologue that is `push rbp; mov rbp, rsp`.
fn macho_links(dir: &Path, id: &str, object: &Path) {
    let image = dir.join(id);

    tool(
        "ld64.lld",
        &[
            "-arch".as_ref(),
            "x86_64".as_ref(),
            "-platform_version".as_ref(),
            "macos".as_ref(),
            "11.0".as_ref(),
            "11.0".as_ref(),
            "-undefined".as_ref(),
            "dynamic_lookup".as_ref(),
            "-o".as_ref(),
            image.as_os_str(),
            object.as_os_str(),
        ],
    );

    let code = decoded(object);
    let by_address: BTreeMap<u64, usize> = code.iter().enumerate().map(|(i, c)| (c.0, i)).collect();
    let unwind = tool(
        "llvm-objdump",
        &["--unwind-info".as_ref(), object.as_os_str()],
    );
    let mut entries = 0;

    for entry in unwind.split("Entry at offset").skip(1) {
        entries += 1;

        let field = |name: &str| {
            entry
                .lines()
                .find_map(|l| l.trim().strip_prefix(name))
                .unwrap_or_else(|| panic!("{id}: no {name} in {entry}"))
                .split_whitespace()
                .next()
                .unwrap()
                .trim_start_matches("0x")
                .to_string()
        };
        let start = u64::from_str_radix(&field("start:"), 16).unwrap();
        let encoding = field("compact encoding:");
        let i = by_address[&start];

        assert_eq!(encoding, "01000000", "{id}: the function at {start:#x}");
        assert_eq!(
            (code[i].1.as_str(), code[i].2.as_str()),
            ("pushq", "%rbp"),
            "{id}: the function at {start:#x}"
        );
        assert_eq!(
            (code[i + 1].1.as_str(), code[i + 1].2.as_str()),
            ("movq", "%rsp, %rbp"),
            "{id}: the function at {start:#x}"
        );
    }

    assert!(entries > 0, "{id}: no compact unwind entries");
}

fn read_back(triple: &str, format: Format) {
    for name in TOOLS {
        pinned(name);
    }

    let dir = TempDir::new(&format!("direct-objects-{triple}"));

    script(dir.path(), "keep-linker.sh", KEEP_LINKER);

    let mut checked = 0;
    let mut failures = Vec::new();

    for case in corpus_cases() {
        let object = match object(dir.path(), &case.source, &case.id, triple) {
            Ok(object) => object,
            Err(e) => {
                failures.push(e);
                continue;
            }
        };
        let checks = std::panic::catch_unwind(|| {
            reads_back(format, &case.id, &object);

            match format {
                Format::Coff => coff_links(dir.path(), &case.id, &object),
                Format::MachO => macho_links(dir.path(), &case.id, &object),
            }
        });

        match checks {
            Ok(()) => checked += 1,
            Err(e) => failures.push(
                e.downcast_ref::<String>()
                    .cloned()
                    .unwrap_or_else(|| format!("{}: a check failed", case.id)),
            ),
        }
    }

    assert!(
        failures.is_empty(),
        "{} of {} corpus programs fail for {triple}:\n{}",
        failures.len(),
        failures.len() + checked,
        failures.join("\n")
    );
    assert!(checked > 0, "no corpus program was checked");
}

#[test]
fn windows_x64_objects_read_back() {
    read_back("x86_64-pc-windows-msvc", Format::Coff);
}

#[test]
fn macos_x86_64_objects_read_back() {
    read_back("x86_64-apple-darwin", Format::MachO);
}

/// Windows programs that take a foreign procedure's address (the C variadic calls) or read a C
/// runtime variable. COFF has no GOT: a procedure's address is its import thunk's, through a
/// `REL32`. A variable goes through the pointer `__imp_name` only when the toolchain says its
/// library is a DLL that exports it, as LLVM decides; the C runtime's `_HUGE` is referenced by
/// name, or the link misses `__imp__HUGE`.
#[test]
fn windows_objects_take_foreign_addresses_and_name_c_runtime_variables() {
    for name in TOOLS {
        pinned(name);
    }

    let dir = TempDir::new("direct-objects-windows-foreigns");
    let regressions = super::repo_root().join("tests/compiler/regressions");

    script(dir.path(), "keep-linker.sh", KEEP_LINKER);

    for (triple, cpu) in [
        ("x86_64-pc-windows-msvc", "x64"),
        ("aarch64-pc-windows-msvc", "arm64"),
    ] {
        for program in [
            "c-variadic-foreign-calls",
            "c-variadic-call-enum-comparison",
        ] {
            let id = format!("{program}-{cpu}");
            let object = object(
                dir.path(),
                &regressions.join(format!("{program}.jai")),
                &id,
                triple,
            )
            .unwrap_or_else(|e| panic!("{e}"));

            if cpu == "x64" {
                coff_links(dir.path(), &id, &object);
            }
        }

        let id = format!("rules-external-data-{cpu}");
        let object = object(
            dir.path(),
            &regressions.join("rules-external-data.jai"),
            &id,
            triple,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let names = undefined(&object);

        assert!(names.iter().any(|n| n == "_HUGE"), "{id}: {names:?}");
        assert!(!names.iter().any(|n| n == "__imp__HUGE"), "{id}: {names:?}");
    }
}
