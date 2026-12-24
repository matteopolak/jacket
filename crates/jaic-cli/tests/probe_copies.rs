//! Interpreted instructions that load or store memory use the program's pointers, as `load` and
//! `store` do. The fault-safe copies are for the compiler's own reads: each one is a system call,
//! and Windows takes many times longer over it than Linux.
use std::fs;

use test_support::TempDir;

/// The `probe-copies` count of checking a program that runs each kind of instruction `rounds`
/// times at compile time.
fn copies(dir: &TempDir, rounds: usize) -> u64 {
    let source = dir.join(format!("probe_{rounds}.jai"));

    fs::write(
        &source,
        format!(
            r#"#import "Basic";
#import "Extensions/SIMD";

Long_Double :: #jaic_type long_double;

work :: () -> u64 {{
    table, indices: u8x16;
    for 0..15 {{ table.lanes[it] = xx it; indices.lanes[it] = xx (15 - it); }}
    total: u128;
    wide: Long_Double = 1;

    for 1..{rounds} {{
        indices = lookup(table, indices);
        total += cast(u128) it;
        wide = wide + wide;

        #if CPU == .X64 {{
            x := indices.lanes.data;
            length: u32 = 16;
            #asm SSE4_2 {{
                movdqu.x v:, [x];
                pcmpestri index:, length, length, v, v, 0x0c;
            }}
        }}
    }}

    return cast,trunc(u64) total + indices.lanes[0];
}}

RESULT :: #run work();
main :: () {{}}
"#
        ),
    )
    .unwrap();

    let output = test_support::jaic!()
        .arg(&source)
        .args(["-check", "-timings_raw", "-no_color"])
        .env(
            "JAIC_STDLIB",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
        )
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    stderr
        .lines()
        .find_map(|line| line.strip_prefix("jaic-stat: probe-copies "))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or_else(|| panic!("no `jaic-stat: probe-copies` line in {stderr}"))
}

#[test]
fn interpreted_instructions_load_and_store_without_probing() {
    let dir = TempDir::new("cli-probe-copies");

    assert_eq!(copies(&dir, 1), copies(&dir, 50));
}

/// A page of memory followed by one that may not be touched: 64 KiB each, which is a whole number
/// of pages on every host (macOS arm64 has 16 KiB ones).
const GUARD_PAGE: &str = r"
#if OS == .WINDOWS {
    Windows :: #import `Windows`;

    guard_page :: () -> *u8 {
        page := cast(*u8) Windows.VirtualAlloc(null, 131072, Windows.MEM_RESERVE | Windows.MEM_COMMIT, Windows.PAGE_READWRITE);
        old: Windows.DWORD;
        Windows.VirtualProtect(page + 65536, 65536, Windows.PAGE_NOACCESS, *old);
        return page;
    }
} else {
    POSIX :: #import `POSIX`;

    guard_page :: () -> *u8 {
        page := cast(*u8) POSIX.mmap(null, 131072, POSIX.PROT_READ | POSIX.PROT_WRITE, POSIX.MAP_PRIVATE | POSIX.MAP_ANONYMOUS, -1, 0);
        POSIX.mprotect(page + 65536, 65536, 0);
        return page;
    }
}
";

/// What the compiler says when `body`, which reads through the pointer expression `ADDRESS`,
/// runs on `address`: in a `#run`, then at run time.
fn reports(dir: &TempDir, name: &str, body: &str, address: &str) -> [String; 2] {
    [
        ("run", "R :: #run work();\nmain :: () {}\n", "-check"),
        ("interp", "main :: () { work(); }\n", "-interp"),
    ]
    .map(|(kind, main, mode)| {
        let source = dir.join(format!("{name}_{kind}.jai"));
        let body = body.replace("ADDRESS", address);
        let guard = GUARD_PAGE.replace('`', "\"");

        fs::write(
            &source,
            format!(
                "#import \"Basic\";\n#import \"Extensions/SIMD\";\n{guard}\n\
                 work :: () -> int {{\n    {body}\n    return 0;\n}}\n{main}"
            ),
        )
        .unwrap();
        let output = test_support::jaic!()
            .arg(&source)
            .args([mode, "-no_color"])
            .env(
                "JAIC_STDLIB",
                concat!(env!("CARGO_MANIFEST_DIR"), "/../../stdlib"),
            )
            .output()
            .unwrap();

        assert_eq!(
            output.status.code(),
            Some(1),
            "{name} at {address} ({kind}): {output:?}"
        );
        String::from_utf8_lossy(&output.stderr).into_owned()
    })
}

#[test]
fn an_instruction_given_a_bad_pointer_reports_it() {
    let dir = TempDir::new("cli-probe-bad-pointers");
    let mut bodies = vec![(
        "lookup",
        "p := cast(*u8x16) (ADDRESS); table: u8x16; r := lookup(<<p, table); print(\"%\\n\", r.lanes[0]);",
    )];

    if cfg!(target_arch = "x86_64") {
        bodies.push((
            "pcmpestri",
            "p := cast(*u8) (ADDRESS); zero: [16] u8; z := zero.data; length: u32 = 1;\n\
             #asm SSE4_2 { movdqu.x v:, [z]; pcmpestri index:, length, length, v, [p], 0x0c; }",
        ));
    }

    // `long double` is wider than `float64`, and so has instructions of its own, only here.
    if cfg!(all(target_os = "linux", target_pointer_width = "64")) {
        bodies.push((
            "long_double",
            "Long_Double :: #jaic_type long_double;\n\
             p := cast(*Long_Double) (ADDRESS); x := <<p + 1; print(\"%\\n\", cast(float64) x);",
        ));
    }

    for (name, body) in bodies {
        for (at, address, expected) in [
            ("null", "0", "null pointer"),
            (
                "unmapped",
                "0x5000_0000_0000",
                "16 bytes at 0x500000000000 cannot be read",
            ),
            // The real instruction reads all 16 bytes, whatever its explicit length.
            (
                "crossing",
                "cast(u64) guard_page() + 65536 - 8",
                "cannot be read",
            ),
        ] {
            for report in reports(&dir, &format!("{name}_{at}"), body, address) {
                assert!(report.contains(expected), "{name}, {at}: {report}");
            }
        }
    }
}

/// The pages an instruction found readable are forgotten when the program takes access away,
/// through the foreign procedure or a system call of its own.
#[test]
fn an_instruction_reports_a_page_protected_after_it_read_it() {
    let dir = TempDir::new("cli-probe-protected");
    let mut protects = vec![(
        "procedure",
        "#if OS == .WINDOWS { old: Windows.DWORD; Windows.VirtualProtect(page, 4096, Windows.PAGE_NOACCESS, *old); } else { POSIX.mprotect(page, 4096, 0); }",
    )];

    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        protects.push((
            "syscall",
            "#asm SYSCALL_SYSRET { mov.q call: gpr === a, 10; mov.q at: gpr === di, page; mov.q size: gpr === si, 4096; mov.q access: gpr === d, 0; syscall t1:, t2:, call; }",
        ));
    }

    for (name, protect) in protects {
        let body = format!(
            "page := guard_page(); p := cast(*u8x16) (ADDRESS); table: u8x16;\n\
             r := lookup(<<p, table); print(\"%\\n\", r.lanes[0]);\n\
             {protect}\n\
             r = lookup(<<p, table); print(\"%\\n\", r.lanes[0]);"
        );

        for report in reports(&dir, name, &body, "page") {
            assert!(report.contains("16 bytes at"), "{name}: {report}");
        }
    }
}
