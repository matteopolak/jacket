//! Ours: an object of the Mach-O writer links with the system C driver and runs. This is the one
//! check that needs a Mac, because a Mach-O file cannot be linked or run anywhere else:
//! `cargo nextest run -p jaic-object macho_links` on macOS. Off macOS it is ignored.
mod macho_script;

use std::process::Command;

use jaic_object::Machine;
use macho_script::{dir, hello, spec};

#[test]
#[cfg_attr(
    not(target_os = "macos"),
    ignore = "links and runs a Mach-O object: needs a macOS host"
)]
fn macho_links() {
    assert!(
        std::env::consts::OS == "macos",
        "this test links and runs a Mach-O object, so it needs macOS: run \
         `cargo nextest run -p jaic-object macho_links` on a Mac (the linker-only checks that \
         run anywhere are `macho_lld`)"
    );

    let machine = if cfg!(target_arch = "aarch64") {
        Machine::A64
    } else {
        Machine::X64
    };
    let (dir, scratch, obj) = dir("links");
    let mut sink = jaic_object::create(spec(machine, Some((11, 0))), &scratch).unwrap();

    hello(&mut *sink, machine);
    sink.finish(&obj).unwrap();
    let exe = dir.join("hello");
    let link = Command::new("cc")
        .arg(&obj)
        .arg("-o")
        .arg(&exe)
        .output()
        .expect("`cc` is needed (xcode-select --install)");

    assert!(
        link.status.success(),
        "{}",
        String::from_utf8_lossy(&link.stderr)
    );
    let run = Command::new(&exe).output().unwrap();

    assert!(run.status.success());
    // `greet` loads the string plus six.
    assert_eq!(String::from_utf8_lossy(&run.stdout), "from jaic\n");
    std::fs::remove_dir_all(&dir).unwrap();
}
