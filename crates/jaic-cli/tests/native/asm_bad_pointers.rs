//! The interpreter reports an `#asm` memory operand through a bad pointer instead of crashing.
use test_support::TempDir;
use test_support::jaic;

/// A page of memory followed by one that may not be touched.
const GUARD_PAGE: &str = r"
#if OS == .WINDOWS {
    Windows :: #import `Windows`;

    guard_page :: () -> *u8 {
        page := cast(*u8) Windows.VirtualAlloc(null, 8192, Windows.MEM_RESERVE | Windows.MEM_COMMIT, Windows.PAGE_READWRITE);
        old: Windows.DWORD;
        Windows.VirtualProtect(page + 4096, 4096, Windows.PAGE_NOACCESS, *old);
        return page;
    }
} else {
    POSIX :: #import `POSIX`;

    guard_page :: () -> *u8 {
        page := cast(*u8) POSIX.mmap(null, 8192, POSIX.PROT_READ | POSIX.PROT_WRITE, POSIX.MAP_PRIVATE | POSIX.MAP_ANONYMOUS, -1, 0);
        POSIX.mprotect(page + 4096, 4096, 0);
        return page;
    }
}
";

/// What the compiler says when `block`, built for `cpu`, gets `address` in `p`: in a `#run`, then
/// in an interpreted program.
fn reports(dir: &TempDir, name: &str, cpu: &str, block: &str, address: &str) -> [String; 2] {
    [
        ("run", "R :: #run work();\nmain :: () {}\n", "-check"),
        ("interp", "main :: () { work(); }\n", "-interp"),
    ]
    .map(|(kind, main, mode)| {
        let source = dir.join(format!("{name}_{kind}.jai"));
        let guard = GUARD_PAGE.replace('`', "\"");
        let guarded = if cpu == "x64" {
            ".X64"
        } else {
            ".ARM64"
        };

        std::fs::write(
            &source,
            format!(
                "#import \"Basic\";\n{guard}\n\
                 work :: () -> int {{\n    p := cast(*u8) ({address});\n    \
                 #if CPU == {guarded} {{\n        {block}\n    }}\n    return 0;\n}}\n{main}"
            ),
        )
        .unwrap();
        let output = jaic!()
            .arg(&source)
            .args([mode, "-cpu", cpu, "-no_color"])
            .output()
            .unwrap();

        assert_eq!(output.status.code(), Some(1), "{name} ({kind}): {output:?}");
        String::from_utf8_lossy(&output.stderr).into_owned()
    })
}

#[test]
fn asm_reports_a_bad_pointer_operand() {
    let dir = TempDir::new("native-asm-bad-pointers");
    let blocks = [
        (
            "x86-load",
            "x64",
            "#asm { mov.q value:, [p]; }",
            "read",
            true,
        ),
        ("x86-store", "x64", "#asm { mov.q [p], 1; }", "write", true),
        (
            "x86-update",
            "x64",
            "#asm { add.q [p], 1; }",
            "update",
            true,
        ),
        (
            "x86-compare",
            "x64",
            "zero: [16] u8; z := zero.data; length: u32 = 1;\n\
             #asm SSE4_2 { movdqu.x v:, [z]; pcmpestri index:, length, length, v, [p], 0x0c; }",
            "read",
            true,
        ),
    ];

    for (block_name, cpu, block, access, crosses) in blocks {
        // A read and write in one may be refused at either.
        let cannot = match access {
            "read" => "cannot be read",
            "write" => "cannot be written",
            _ => "cannot be",
        };
        let mut addresses = vec![
            ("null", "0", "null pointer"),
            ("unmapped", "0x5000_0000_0000", cannot),
        ];

        if crosses {
            addresses.push(("crossing", "cast(u64) guard_page() + 4096 - 4", cannot));
        }

        for (at, address, expected) in addresses {
            let name = format!("{block_name}-{at}");

            for report in reports(&dir, &name, cpu, block, address) {
                assert!(report.contains(expected), "{name}: {report}");
            }
        }
    }
}
