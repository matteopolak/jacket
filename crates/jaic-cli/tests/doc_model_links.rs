//! `jaic -doc_model` resolves the links in a library's doc comments without reading the whole
//! standard library for each one.
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use test_support::repo::stdlib;

/// The standard library's `rpmalloc` links to many names its internal engine declares.
/// Resolving each by parsing every module of the standard library took longer than ten minutes.
#[test]
fn a_library_that_links_to_names_of_an_internal_module_gets_its_model_quickly() {
    let library = stdlib().join("rpmalloc");
    let mut child = Command::new(env!("CARGO_BIN_EXE_jaic"))
        .env("JAIC_STDLIB", stdlib())
        .arg("-doc_model")
        .arg(&library)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();

        stdout.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }

        if started.elapsed() > Duration::from_secs(120) {
            child.kill().unwrap();
            panic!(
                "the doc model of {} took over two minutes",
                library.display()
            );
        }

        std::thread::sleep(Duration::from_millis(100));
    };

    assert!(status.success());
    let model: serde_json::Value = serde_json::from_slice(&reader.join().unwrap()).unwrap();

    assert!(model["docs"].as_str().unwrap().contains("[heap_acquire]"));
}
