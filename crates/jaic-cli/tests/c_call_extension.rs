//! Ours: a C call on a target whose ABI has the caller widen narrow integers says how, so the
//! backend does not leave the upper bits of the register undefined.

use test_support::TempDir;

const SOURCE: &str = r#"
#import "Basic";
libc :: #library,system "c";
abs :: (value: s32) -> s32 #c_call #foreign libc;
narrow :: (a: s32, b: u8, c: s16, d: bool, e: s64) -> u16 #c_call { return cast(u16) (a + b + c + e); }
main :: () {
    print("%\n", abs(-3));
    print("%\n", narrow(1, 2, 3, true, 4));
}
"#;

#[test]
fn c_calls_on_big_endian_targets_extend_narrow_integers() {
    let dir = TempDir::new("c-call-extension");

    std::fs::write(dir.join("main.jai"), SOURCE).unwrap();

    // Cross builds may lack a linker, but emit_ir is written before linking.
    for target in ["s390x-unknown-linux-gnu", "powerpc64-unknown-linux-gnu"] {
        if !test_support::llvm_has_backend!(target) {
            continue;
        }

        let output = test_support::jaic!()
            .args(["-backend", "llvm"])
            .args([
                "main.jai", "-target", target, "-emit_ir", "main.ll", "-exe", "main",
            ])
            .current_dir(&dir)
            .output()
            .unwrap();
        let ir = std::fs::read_to_string(dir.join("main.ll")).unwrap_or_else(|e| {
            panic!("{target}: {e}: {}", String::from_utf8_lossy(&output.stderr))
        });
        let line = |prefix: &str, name: &str| {
            ir.lines()
                .find(|line| line.starts_with(prefix) && line.contains(name))
                .unwrap_or_else(|| panic!("{target}: no `{prefix}` of {name}"))
                .to_string()
        };
        let called = ir
            .lines()
            .find(|line| line.contains("call ") && line.contains("@abs("))
            .unwrap_or_else(|| panic!("{target}: no call of abs"));
        let defined = line("define ", "@narrow.");

        assert!(
            called.contains("call signext i32 @abs(i32 signext"),
            "{target}: {called}"
        );
        assert!(
            defined.contains("zeroext i16 @narrow.")
                && defined.contains(
                    "(i32 signext %0, i8 zeroext %1, i16 signext %2, i8 zeroext %3, i64 %4)"
                ),
            "{target}: {defined}"
        );
    }
}
