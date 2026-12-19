//! Ours: objects of the Mach-O writer link with `ld64.lld` (no SDK: undefined symbols are looked
//! up dynamically) and the linked code calls where the sink calls said, which is what the
//! implicit addends and the in-place resolution must get right. The linked file cannot run here;
//! `macho_links` in `macho_link.rs` runs it on a Mac.
mod macho_script;

use std::process::Command;

use jaic_object::Machine;
use macho_script::{dir, hello, llvm_tool, spec};

fn run(tool: &str, args: &[&std::ffi::OsStr]) -> String {
    let out = Command::new(llvm_tool(tool))
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("{tool} is needed ({e}); apt install lld-23 llvm-23"));

    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn link_and_disassemble(machine: Machine) -> String {
    let (dir, scratch, obj) = dir(&format!("lld-{machine:?}"));
    let mut sink = jaic_object::create(spec(machine, Some((11, 0))), &scratch).unwrap();

    hello(&mut *sink, machine);
    sink.finish(&obj).unwrap();
    let exe = dir.join("hello");
    let arch = if machine == Machine::X64 {
        "x86_64"
    } else {
        "arm64"
    };
    let link = Command::new(llvm_tool("ld64.lld"))
        .args(["-arch", arch, "-platform_version", "macos", "11.0", "11.0"])
        .args(["-e", "_main", "-undefined", "dynamic_lookup"])
        .arg(&obj)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap_or_else(|e| panic!("ld64.lld is needed ({e}); apt install lld-23"));

    assert!(
        link.status.success() && link.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&link.stderr)
    );
    let text = run(
        "llvm-objdump",
        &[
            "--macho".as_ref(),
            "-d".as_ref(),
            "--no-show-raw-insn".as_ref(),
            "--section-headers".as_ref(),
            exe.as_os_str(),
        ],
    );

    std::fs::remove_dir_all(&dir).unwrap();
    text
}

/// The hexadecimal number after `marker` in `text`.
fn hex_after(text: &str, marker: &str) -> u64 {
    let rest = &text[text
        .find(marker)
        .unwrap_or_else(|| panic!("{marker} in\n{text}"))
        + marker.len()..];
    let digits: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();

    u64::from_str_radix(&digits, 16).unwrap()
}

/// The address of the `__const` section, where the string is.
fn const_vma(text: &str) -> u64 {
    let line = text.lines().find(|l| l.contains("__const")).unwrap();

    u64::from_str_radix(line.split_whitespace().nth(3).unwrap(), 16).unwrap()
}

#[test]
fn x64_links_and_calls_where_it_should() {
    let text = link_and_disassemble(Machine::X64);

    // `main` calls `greet` (resolved in place), which loads the string plus six, then jumps to the
    // stub of `puts`.
    assert!(text.contains("callq\t_greet.1"), "{text}");
    assert!(text.contains("symbol stub for: _puts"), "{text}");
    let at = hex_after(&text, "greet.1:\n");
    let disp = hex_after(&text, "leaq\t0x");

    assert_eq!(at + 7 + disp, const_vma(&text) + 6, "{text}");
}

#[test]
fn a64_links_and_calls_where_it_should() {
    let text = link_and_disassemble(Machine::A64);

    assert!(text.contains("bl\t_greet.1"), "{text}");
    assert!(text.contains("symbol stub for: _puts"), "{text}");
    // The pair `adrp` and `add` reaches the string plus six.
    let want = const_vma(&text) + 6;

    assert_eq!(
        hex_after(&text, "adrp\tx0, 0 ; 0x"),
        want & !0xfff,
        "{text}"
    );
    assert_eq!(hex_after(&text, "add\tx0, x0, #0x"), want & 0xfff, "{text}");
}
