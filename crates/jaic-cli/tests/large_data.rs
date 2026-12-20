//! A global more than 8 MiB into a data section, or a field that far into one global, is read
//! correctly by every code generator: arm64 macOS stores a symbol's addend in 24 bits.
use std::process::Command;

use test_support::{TempDir, jaic};

const SOURCE: &str = r#"#import "Basic";
#import "Compiler";

N :: 9 * 1024 * 1024;

Big :: struct { head: [N] u8; tail: s64; }
big: Big;

make :: (k: u8) -> [] u8 {
    a := NewArray(N, u8);
    for 0..N-1 a[it] = cast(u8)((it + k) % 251);
    return a;
}

main :: () {
    first :: #run add_global_data(make(1), .READ_ONLY);
    second :: #run add_global_data(make(2), .READ_ONLY);
    third :: #run add_global_data(xx "tail-bytes", .READ_ONLY);

    last := N - 40;
    pointer := *first[last];

    big.tail = 77;
    big.head[N - 1] = 5;

    print("% % % % % % %\n", first[last], second[last], third[3], pointer.*, big.tail, big.head[N - 1], first.count);
}
"#;

/// `first[last]` is `(last + 1) % 251` and `second[last]` is `(last + 2) % 251`.
const EXPECTED: &str = "47 48 108 47 77 5 9437184\n";

fn build_and_run(backend: &str) {
    let dir = TempDir::new(&format!("large-data-{backend}"));
    let source = dir.write("main.jai", SOURCE);
    let exe = dir.join(if cfg!(windows) {
        "out.exe"
    } else {
        "out"
    });
    let build = jaic!()
        .args(["-backend", backend, "-quiet", "-exe"])
        .arg(&exe)
        .arg(&source)
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );

    let run = Command::new(&exe).output().unwrap();

    assert!(run.status.success(), "{:?}", run.status);
    assert_eq!(String::from_utf8_lossy(&run.stdout), EXPECTED);
}

#[test]
fn llvm_reads_data_past_8_mib() {
    build_and_run("llvm");
}

#[test]
fn cranelift_reads_data_past_8_mib() {
    build_and_run("cranelift");
}

#[test]
fn direct_reads_data_past_8_mib() {
    build_and_run("direct");
}
