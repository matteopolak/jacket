//! An intercepted workspace does not export what no metaprogram can read.
use std::{fs, path::PathBuf, process::Command};

fn fixture() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/intercepted-front-end")
}

/// Blocks the front end allocated building `dir/meta.jai`, from `-timings_raw`.
fn front_end_allocations(dir: &std::path::Path) -> u64 {
    let output = Command::new(env!("CARGO_BIN_EXE_jaic"))
        .arg(dir.join("meta.jai"))
        .args(["-timings_raw", "-no_color"])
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
        .find_map(|line| line.strip_prefix("jaic-alloc: front end "))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|blocks| blocks.parse().ok())
        .unwrap_or_else(|| panic!("no jaic-alloc line in {stderr}"))
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    fs::create_dir_all(to).unwrap();

    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());

        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn a_library_of_the_program_naming_the_typechecked_message_costs_nothing() {
    let named = front_end_allocations(&fixture());
    // The same program with the message's name changed in the library, so that nothing names it.
    let unnamed_dir =
        std::env::temp_dir().join(format!("intercepted-front-end-{}", std::process::id()));

    copy_dir(&fixture(), &unnamed_dir);
    let module = unnamed_dir.join("modules/Inert/module.jai");
    let text = fs::read_to_string(&module).unwrap();

    assert!(text.contains("Message_Typechecked"));
    fs::write(
        &module,
        text.replace("Message_Typechecked", "Message_Typecheckee"),
    )
    .unwrap();
    let unnamed = front_end_allocations(&unnamed_dir);

    fs::remove_dir_all(&unnamed_dir).ok();
    // Exporting the program's 200 declarations in full allocates about 9% more.
    assert!(
        named * 100 <= unnamed * 102,
        "naming the message in the program's library allocated {named} blocks, not {unnamed}"
    );
}
