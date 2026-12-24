//! The client of `Extensions/Http` under WASI, which has no `fetch`: a request is refused as
//! unsupported. The browser's side is checked by `tools/browser/check_http_browser.ts`.
use test_support::{TempDir, toolchain};

const PROGRAM: &str = r#"#import "Basic";
#import "Extensions/Http";

main :: () {
    _, error := get_text("http://127.0.0.1:1/");
    print("% %\n", error.kind, error_text(error));
}
"#;

#[test]
fn http_is_unsupported_under_wasi() {
    if cfg!(windows)
        || toolchain::node().is_none()
        || !toolchain::buildable("wasm64-unknown-unknown")
    {
        return;
    }

    let dir = TempDir::new("http-wasi");

    dir.write("program.jai", PROGRAM);

    let output = test_support::jaic!()
        .current_dir(dir.path())
        .args(["program.jai", "-os", "wasm", "-exe", "program.wasm"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = toolchain::node()
        .unwrap()
        .arg(test_support::repo::path("tools/wasi_run.ts"))
        .arg(dir.join("program.wasm"))
        .output()
        .unwrap();

    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "UNSUPPORTED this WebAssembly host has no HTTP: the client needs a web page\n",
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
}
