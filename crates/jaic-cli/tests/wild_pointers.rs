//! A wild pointer in compile-time code fails the compile with an error instead of killing jaic.
#![cfg(all(
    any(target_os = "macos", target_os = "linux", windows),
    any(target_arch = "x86_64", target_arch = "aarch64")
))]

use test_support::TempDir;

fn check(name: &str, source: &str) -> (std::process::ExitStatus, String) {
    let dir = TempDir::new("wild-pointers");
    let file = dir.join(format!("{name}.jai"));

    std::fs::write(&file, source).unwrap();
    let output = test_support::jaic!()
        .arg("-check")
        .arg(&file)
        .output()
        .unwrap();

    (
        output.status,
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn a_wild_read_in_a_run_is_an_error() {
    let (status, err) = check(
        "read",
        "peek :: (p: *int) -> int {\n    return p.*;\n}\n#run {\n    p := cast(*int) 0xdead0000;\n    x := peek(p);\n};\nmain :: () {}\n",
    );

    assert_eq!(status.code(), Some(1), "{err}");
    assert!(
        err.contains("invalid memory access: read from address 0xdead0000 faulted"),
        "{err}"
    );
    assert!(err.contains("read.jai"), "{err}");
    assert!(
        err.contains("while running compile-time code started here"),
        "{err}"
    );
}

#[test]
fn a_wild_write_in_a_run_is_an_error() {
    let (status, err) = check(
        "write",
        "#run {\n    p := cast(*int) 0xdead0000;\n    p.* = 5;\n};\nmain :: () {}\n",
    );

    assert_eq!(status.code(), Some(1), "{err}");
    assert!(
        err.contains("invalid memory access: write to address 0xdead0000 faulted"),
        "{err}"
    );
}

/// Checks a run whose access on the line marked `// here` faults, after a call on another line.
#[track_caller]
fn faults_here(name: &str, body: &str) -> String {
    let source = format!(
        "#import \"Basic\";\nS :: struct {{ a: [40] int; }}\nf :: () {{\n{body}}}\n#run f();\nmain :: () {{}}\n"
    );
    let line = 1 + source
        .lines()
        .position(|l| l.contains("// here"))
        .expect("a marked line");
    let (status, err) = check(name, &source);

    assert_eq!(status.code(), Some(1), "{err}");
    assert!(err.contains("invalid memory access"), "{err}");
    assert!(
        err.contains(&format!("{name}.jai:{line}:")),
        "not at line {line}: {err}"
    );

    err
}

#[test]
fn a_wild_access_is_reported_at_its_own_line() {
    faults_here(
        "store",
        "    a := 1;\n    print(\"%\\n\", a);\n    b := cast(*int) 0x1234_5678_9000;\n    b[0] = 7; // here\n",
    );
    faults_here(
        "load",
        "    b := cast(*u8) 0x1234_5678_9000;\n    print(\"a\\n\");\n    x := 1;\n    c := b[3]; // here\n    print(\"% %\\n\", c, x);\n",
    );
    faults_here(
        "copy",
        "    s: S;\n    b := cast(*S) 0x1234_5678_9000;\n    print(\"a\\n\");\n    s.a[1] = 2;\n    b.* = s; // here\n",
    );
    faults_here(
        "memcpy",
        "    s: S;\n    b := cast(*S) 0x1234_5678_9000;\n    print(\"a\\n\");\n    s.a[1] = 2;\n    memcpy(*s, b, size_of(S)); // here\n",
    );
}

#[test]
fn a_wild_access_in_a_loop_is_reported_at_its_own_line() {
    faults_here(
        "looped",
        "    b := cast(*int) 0x1234_5678_9000;\n    good: [4] int;\n    print(\"a\\n\");\n    p := good.data;\n    for i: 0..9 {\n        if i == 3 p = b;\n        p[i & 1] = i; // here\n        good[0] += i;\n    }\n",
    );
}

#[test]
fn the_first_of_two_accesses_to_a_wild_address_is_reported() {
    faults_here(
        "twice",
        "    b := cast(*int) 0x1234_5678_9000;\n    print(\"a\\n\");\n    b[0] = 7; // here\n    b[0] = 8;\n",
    );
}

/// Such an address faults without an x86-64 processor saying which it was.
#[test]
fn an_access_to_an_impossible_address_is_reported_at_its_own_line() {
    let err = faults_here(
        "impossible",
        "    b := cast(*int) 0x7234_5678_9000_1000;\n    print(\"a\\n\");\n    x := 1;\n    b[0] = x; // here\n",
    );

    assert!(
        err.contains("write to address 0x7234567890001000 faulted"),
        "{err}"
    );
}

/// The first call of `print` makes the run wait for its body and go on later.
#[test]
fn a_wild_access_after_a_wait_lists_the_calls_around_it() {
    let (status, err) = check(
        "nested",
        "#import \"Basic\";\ng :: (b: *int) {\n    print(\"a\\n\");\n    b[0] = 7;\n}\nf :: () {\n    g(cast(*int) 0x1234_5678_9000);\n}\n#run f();\nmain :: () {}\n",
    );

    assert_eq!(status.code(), Some(1), "{err}");
    assert!(err.contains("nested.jai:4:5: error"), "{err}");
    assert!(err.contains("`g` at "), "{err}");
    assert!(err.contains("`f` at "), "{err}");
}
