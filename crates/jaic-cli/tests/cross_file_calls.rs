//! Compile-time code of a Linux or macOS cross build reads and writes this machine's files,
//! whatever system it is: on Windows the interpreter answers the target's calls.
use test_support::TempDir;

const PROGRAM: &str = r#"
#import "Basic";
#import "Compiler";
#import "File";

#run {
    ok := make_directory_if_it_does_not_exist("made");
    assert(ok);
    assert(write_entire_file("made/out.txt", "written\n"));

    text, read := read_entire_file("made/out.txt");
    assert(read && text == "written\n");

    absolute, found := get_absolute_path("made");
    assert(found);

    // The paths the program got back, handed to the compiler.
    set_build_options_dc(.{do_output=false});
    compiler_add_library_search_directory(absolute);

    w := compiler_create_workspace("child");
    options := get_build_options(w);
    import_path: [..] string;
    array_add(*import_path, ..options.import_path);
    array_add(*import_path, tprint("%/modules", absolute));
    options.import_path = import_path;
    set_build_options(options, w);
    set_build_options_dc(.{do_output=false}, w);
    add_build_file(tprint("%/child.jai", absolute), w);
}

main :: () {}
"#;

fn check(os: &str) {
    let dir = TempDir::new(&format!("cross-file-calls-{os}-{}", std::process::id()));
    let modules = dir.join("made/modules");

    std::fs::create_dir_all(&modules).unwrap();
    std::fs::write(dir.join("main.jai"), PROGRAM).unwrap();
    std::fs::write(modules.join("Added.jai"), "ADDED :: 1;\n").unwrap();
    std::fs::write(
        dir.join("made/child.jai"),
        "#import \"Added\";\n#assert ADDED == 1;\nmain :: () {}\n",
    )
    .unwrap();

    let output = test_support::jaic!()
        .args(["main.jai", "-check", "-quiet", "-os", os])
        .current_dir(&*dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "-os {os}:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("made/out.txt")).unwrap(),
        "written\n"
    );
}

#[test]
fn a_linux_cross_build_uses_this_machines_files_at_compile_time() {
    check("linux");
}

#[test]
fn a_macos_cross_build_uses_this_machines_files_at_compile_time() {
    check("macos");
}
