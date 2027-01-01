//! A metaprogram sees the same messages in the same order every time it runs, whatever the number
//! of threads. `tests/compiler/message-order/build.jai` checks what the spec promises about that order
//! and prints one log for each workspace it builds.
use test_support::TempDir;

const DRIVER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/compiler/message-order/build.jai"
);

fn log(settings: &[&str]) -> String {
    let dir = TempDir::new("cli-message-order");
    let output = test_support::jaic!()
        .arg(DRIVER)
        .arg("-exe")
        .arg(dir.join("driver"))
        .args(settings)
        .arg("-")
        .arg(&*dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{settings:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn messages_arrive_in_one_order() {
    let first = log(&[]);

    for name in ["main", "second", "broken", "written", "linked", "after"] {
        assert!(
            first.contains(&format!("== {name}\n")),
            "no log for {name}:\n{first}"
        );
    }

    for settings in [
        &[][..],
        &["-threads", "1"],
        &["-threads", "8"],
        &["-serial_parse"],
        &["-parse_threads", "8"],
    ] {
        assert_eq!(log(settings), first, "{settings:?}");
    }
}
