//! Source that compile-time code adds, and when the metaprogram is told about it.
use std::path::PathBuf;

use test_support::process::success_with_stdout as success;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/build-strings")
        .join(name)
}

/// A global that a macro declares with `add_build_string` from a body is visible to the
/// procedures that use it, whichever is checked first.
#[test]
fn a_global_added_from_a_body_is_visible_to_the_other_bodies() {
    success(
        test_support::jaic!()
            .arg(fixture("global-from-macro.jai"))
            .arg("-interp")
            .output()
            .unwrap(),
        "0\n5\n",
    );
}

/// Adds text that names a procedure of `Math` only where the target leaves it out, and nothing
/// of `Sort`.
const ADDS_TEXT: &str = r#"#import "Basic";
#import "Compiler";

ADDED :: #string END
root_of_four :: () -> float {
    #if CPU == .CUSTOM return sqrt(4.0);
    else return 2;
}
END

#run {
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    set_build_options(options, w);
    add_build_file(tprint("%main.jai", #filepath), w);
    add_build_string(ADDED, w);
}
"#;

/// An import that only added text names, in a branch the target leaves out, is used. One that
/// nothing names is still reported.
#[test]
fn an_import_that_only_added_text_names_is_used() {
    let dir = std::env::temp_dir().join(format!("jaic-added-text-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("main.jai"),
        "#import \"Math\";\n#import \"Sort\";\nmain :: () {}\n",
    )
    .unwrap();
    std::fs::write(dir.join("build.jai"), ADDS_TEXT).unwrap();
    let output = test_support::jaic!()
        .arg(dir.join("build.jai"))
        .args(["-check", "-no_color"])
        .output()
        .unwrap();

    std::fs::remove_dir_all(&dir).ok();
    let text = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{text}");
    assert!(text.contains(r#"unused import "Sort""#), "{text}");
    assert!(!text.contains(r#"unused import "Math""#), "{text}");
}
