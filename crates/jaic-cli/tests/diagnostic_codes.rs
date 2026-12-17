//! Diagnostics that point at a mistake the language makes easy, and the per-code `-A`, `-W` and
//! `-D` flags that decide how loud a warning is. The codes are described by `jacket explain`.
use std::path::Path;
use std::process::{Command, Output};

use test_support::TempDir;

const JAIC: &str = env!("CARGO_BIN_EXE_jaic");

/// Writes `files` (name and text) into a fresh folder and checks the first one with `args`.
fn check(name: &str, files: &[(&str, &str)], args: &[&str]) -> Output {
    let dir = TempDir::new(name);

    for (file, text) in files {
        std::fs::write(Path::new(dir.path()).join(file), text).unwrap();
    }

    Command::new(JAIC)
        .current_dir(dir.path())
        .arg(files[0].0)
        .arg("-check")
        .arg("-no_color")
        .args(args)
        .output()
        .unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const SHIFTS: &str = "#import \"Basic\";
main :: () {
    low: u8 = 0x12;
    shifted_first := cast(u16) low << 8;
    widened_first := (cast(u16) low) << 8;
    kept_narrow := cast(u16) (low << 8);
    combined := cast(u16) low << 8 | low;
    wide := cast(u64) 1 << 40;
    print(\"%\\n\", shifted_first + widened_first + kept_narrow + combined + cast(u16) wide);
}
";

/// A cast binds more loosely than a shift, so `cast(u16) low << 8` shifts a `u8`.
#[test]
fn a_shift_before_a_widening_cast_warns() {
    let output = check("cast-shift", &[("shift.jai", SHIFTS)], &[]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stderr(&output);

    assert_eq!(
        text.matches("warning[cast-shift-precedence]").count(),
        2,
        "{text}"
    );
    assert!(
        text.contains("shift.jai:4:22: warning[cast-shift-precedence]: this shifts in `u8` before casting to `u16`"),
        "{text}"
    );
    assert!(
        text.contains("shift.jai:7:17: warning[cast-shift-precedence]"),
        "{text}"
    );
    assert!(
        text.contains("help: widen first with `(cast(u16) value) << count`"),
        "{text}"
    );
}

#[test]
fn a_warning_can_be_allowed_or_denied_by_code() {
    let allowed = check(
        "cast-shift-allow",
        &[("shift.jai", SHIFTS)],
        &["-A", "cast-shift-precedence"],
    );

    assert_eq!(allowed.status.code(), Some(0));
    assert!(stderr(&allowed).is_empty(), "{}", stderr(&allowed));

    let denied = check(
        "cast-shift-deny",
        &[("shift.jai", SHIFTS)],
        &["-D", "cast-shift-precedence"],
    );

    assert_eq!(denied.status.code(), Some(1), "{}", stderr(&denied));
    assert!(
        stderr(&denied).contains("error[cast-shift-precedence]:"),
        "{}",
        stderr(&denied)
    );

    // A later flag wins, and `-Dwarnings` is the whole group.
    let later = check(
        "cast-shift-order",
        &[("shift.jai", SHIFTS)],
        &["-Dwarnings", "-A", "cast-shift-precedence"],
    );

    assert_eq!(later.status.code(), Some(0), "{}", stderr(&later));
    let group = check(
        "cast-shift-group",
        &[("shift.jai", SHIFTS)],
        &["-D", "warnings"],
    );

    assert_eq!(group.status.code(), Some(1), "{}", stderr(&group));
}

#[test]
fn the_level_flags_check_their_codes() {
    let typo = check(
        "level-typo",
        &[("shift.jai", SHIFTS)],
        &["-A", "cast-shift-precedense"],
    );

    assert_eq!(typo.status.code(), Some(2), "{}", stderr(&typo));
    assert!(
        stderr(&typo).contains("error[cli-usage]: unknown warning `cast-shift-precedense`\nhelp: did you mean `cast-shift-precedence`?"),
        "{}",
        stderr(&typo)
    );

    let error = check(
        "level-error",
        &[("shift.jai", SHIFTS)],
        &["-A", "type-mismatch"],
    );

    assert_eq!(error.status.code(), Some(2), "{}", stderr(&error));
    assert!(
        stderr(&error).contains("`type-mismatch` is an error"),
        "{}",
        stderr(&error)
    );
}

/// A name the program declares that an import also exports: the program's own is the one used, and
/// nothing is reported.
#[test]
fn a_declaration_that_an_import_also_exports_is_accepted() {
    let source = "#import \"Basic\";\n#import \"Math\";\nPI :: 3;\n#assert PI == 3;\nmain :: () { print(\"%\\n\", PI); }\n";
    let output = check("hides-import", &[("hide.jai", source)], &[]);
    let text = stderr(&output);

    assert!(output.status.success(), "{text}");
    assert!(!text.contains("PI"), "{text}");
}

/// Two declarations of one name in a scope: the error names the first.
#[test]
fn a_repeated_declaration_points_at_the_first() {
    let source =
        "#import \"Basic\";\nM :: #import \"Math\";\nM :: 3;\nmain :: () { print(\"%\\n\", M); }\n";
    let output = check("declared-twice", &[("twice.jai", source)], &[]);
    let text = stderr(&output);

    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(
        text.contains(
            "twice.jai:3:1: error[already-declared-scope]: `M` is already declared in this scope"
        ),
        "{text}"
    );
    assert!(
        text.contains("twice.jai:2:1: note: `M` is first declared here"),
        "{text}"
    );
}

/// A `#scope_file` name is private to its file even when another file `#load`s that one.
#[test]
fn a_scope_file_name_used_from_a_loading_file_suggests_scope_module() {
    let helper = "#scope_file\nclamp_index :: (i: s64) -> s64 { return i; }\n";
    let main = "#import \"Basic\";\n#load \"helper.jai\";\nmain :: () { print(\"%\\n\", clamp_index(3)); }\n";
    let output = check(
        "scope-file",
        &[("main.jai", main), ("helper.jai", helper)],
        &[],
    );
    let text = stderr(&output);

    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(
        text.contains("main.jai:3:27: error[scope-file-name]: unknown identifier `clamp_index`"),
        "{text}"
    );
    assert!(
        text.contains("helper.jai:2:1: note: `clamp_index` is declared here, under `#scope_file`"),
        "{text}"
    );
    assert!(text.contains("help: `#scope_file` names are only visible in `helper.jai`: declare `clamp_index` under `#scope_module`"), "{text}");
}

const DEPRECATED: &str = "\
old_name :: () -> s64 #deprecated { return 1; }
Old_Type :: struct { a: s64; } #deprecated;
OLD_VALUE :: 5 #deprecated;
with_option :: (a: s64, fresh := 1, stale := 2 #deprecated \"use fresh\") -> s64 { return a + fresh + stale; }
main :: () {
    x := old_name() + OLD_VALUE;
    y: Old_Type;
    z := with_option(1) + with_option(1, 2) + with_option(1, stale = 3) + with_option(1, 2, 3);
    print(\"%\\n\", x + y.a + z);
}
#import \"Basic\";
";

/// A use of a declaration marked `#deprecated` warns, and a parameter warns when a call passes it.
#[test]
fn using_a_deprecated_declaration_warns() {
    let output = check("deprecated", &[("old.jai", DEPRECATED)], &[]);
    let text = stderr(&output);

    assert_eq!(output.status.code(), Some(0), "{text}");

    for name in ["old_name", "OLD_VALUE", "Old_Type", "stale"] {
        assert!(
            text.contains(&format!("warning[deprecated_use]: `{name}` is deprecated")),
            "{name}: {text}"
        );
    }

    // `stale` is passed twice (by name and third); the calls that leave it out do not warn.
    assert_eq!(text.matches("`stale` is deprecated").count(), 2, "{text}");
    assert_eq!(text.matches("`fresh` is deprecated").count(), 0, "{text}");
}

const SILENCED_DEPRECATED: &str = "\
old_name :: () -> s64 #deprecated { return 1; }
other_name :: () -> s64 #deprecated { return 2; }
main :: () {
    // jailint: allow(deprecated_use)
    x := old_name();
    y := other_name();
    z := other_name(); // jailint: allow(deprecated-use)
    print(\"%\\n\", x + y + z);
}
#import \"Basic\";
";

/// A `// jailint: allow(...)` comment silences a compiler warning like it silences a lint
/// finding, by its name or by the name it had before the registry.
#[test]
fn an_allow_comment_silences_a_compiler_warning() {
    let output = check(
        "silenced-deprecated",
        &[("old.jai", SILENCED_DEPRECATED)],
        &[],
    );
    let text = stderr(&output);

    assert_eq!(output.status.code(), Some(0), "{text}");
    assert_eq!(text.matches("is deprecated").count(), 1, "{text}");
    assert!(text.contains("`other_name` is deprecated"), "{text}");
    assert!(text.contains("old.jai:6:"), "{text}");
}

/// `allow-file` covers every use in the file, and a category name covers a compiler warning.
#[test]
fn an_allow_file_comment_covers_every_warning_of_that_rule() {
    let text = format!("// jailint: allow-file(deprecated_use)\n{SILENCED_DEPRECATED}");
    let output = check("silenced-file", &[("old.jai", &text)], &[]);

    assert!(
        !stderr(&output).contains("is deprecated"),
        "{}",
        stderr(&output)
    );
}

const OLD_NEW_ARRAY: &str = "\
#import \"Basic\";
main :: () {
    old := NewArray(4, u8, initialized = false);
    new := NewArray(4, u8, initialize = false);
    aligned := NewArray(4, u8, true, 16);
    print(\"%\\n\", old.count + new.count + aligned.count);
}
";

/// `NewArray` still takes `initialized`, with a warning; the new name and positional calls are quiet.
#[test]
fn new_array_warns_for_its_old_argument_name_only() {
    let output = check("old-new-array", &[("array.jai", OLD_NEW_ARRAY)], &[]);
    let text = stderr(&output);

    assert_eq!(output.status.code(), Some(0), "{text}");
    assert_eq!(text.matches("warning[deprecated_use]").count(), 1, "{text}");
    assert!(text.contains("array.jai:3:"), "{text}");
    assert!(text.contains("`initialized` is deprecated"), "{text}");
}

const UNKNOWN_ARGUMENT: &str = "\
build :: (count: s64, initialize := true) -> s64 { return count; }
main :: () { print(\"%\\n\", build(1, initialized = false)); }
#import \"Basic\";
";

/// A named argument one letter off a parameter's name suggests the parameter.
#[test]
fn an_unknown_named_argument_suggests_a_close_parameter() {
    let output = check("unknown-argument", &[("arg.jai", UNKNOWN_ARGUMENT)], &[]);
    let text = stderr(&output);

    assert!(text.contains("no parameter named `initialized`"), "{text}");
    assert!(text.contains("did you mean `initialize`?"), "{text}");
}

/// A project the file is in: a `jacket.toml` with `settings` and the deprecated program.
fn check_in_project(name: &str, settings: &str, args: &[&str]) -> Output {
    let dir = TempDir::new(name);

    std::fs::write(dir.path().join("jacket.toml"), settings).unwrap();
    std::fs::create_dir(dir.path().join("src")).unwrap();
    std::fs::write(dir.path().join("src/old.jai"), DEPRECATED).unwrap();
    std::fs::create_dir(dir.path().join("tests")).unwrap();
    std::fs::write(dir.path().join("tests/old.jai"), DEPRECATED).unwrap();

    Command::new(JAIC)
        .current_dir(dir.path())
        .arg("src/old.jai")
        .arg("-check")
        .arg("-no_color")
        .args(args)
        .output()
        .unwrap()
}

/// The `[lint]` section of the project's `jacket.toml` sets the level of a warning `jaic`
/// makes, by its name or one it had before; a flag wins over it.
#[test]
fn a_jacket_toml_level_applies_to_the_compiler_warnings() {
    let allowed = check_in_project(
        "toml-allow",
        "[lint.rules]\ndeprecated_use = \"allow\"\n",
        &[],
    );

    assert_eq!(allowed.status.code(), Some(0), "{}", stderr(&allowed));
    assert!(
        !stderr(&allowed).contains("is deprecated"),
        "{}",
        stderr(&allowed)
    );

    let denied = check_in_project(
        "toml-deny",
        "[lint.rules]\n\"deprecated-use\" = \"deny\"\n",
        &[],
    );

    assert_ne!(denied.status.code(), Some(0), "{}", stderr(&denied));
    assert!(
        stderr(&denied).contains("error[deprecated_use]"),
        "{}",
        stderr(&denied)
    );

    let flag = check_in_project(
        "toml-flag",
        "[lint.rules]\ndeprecated_use = \"deny\"\n",
        &["-W", "deprecated_use"],
    );

    assert_eq!(flag.status.code(), Some(0), "{}", stderr(&flag));
    assert!(
        stderr(&flag).contains("warning[deprecated_use]"),
        "{}",
        stderr(&flag)
    );
}

/// A rule `jailint` owns can be named in `[lint.rules]` and on the command line: only the tool
/// that owns it acts on it, and a name nothing owns is still an error.
#[test]
fn a_jailint_rule_name_is_accepted_and_an_unknown_one_is_not() {
    let named = check_in_project(
        "toml-jailint",
        "[lint.rules]\nfloat_equality = \"deny\"\n",
        &["-A", "float_equality"],
    );

    assert_eq!(named.status.code(), Some(0), "{}", stderr(&named));

    let unknown = check_in_project(
        "toml-unknown",
        "[lint.rules]\nfloat_equalty = \"deny\"\n",
        &[],
    );

    assert_ne!(unknown.status.code(), Some(0));
    assert!(
        stderr(&unknown).contains("unknown rule `float_equalty`"),
        "{}",
        stderr(&unknown)
    );
}

/// `[[lint.overrides]]` sets a level for the files whose paths match.
#[test]
fn a_jacket_toml_override_applies_to_the_files_it_matches() {
    let settings =
        "[[lint.overrides]]\npaths = [\"src/**\"]\nrules = { deprecated_use = \"allow\" }\n";
    let output = check_in_project("toml-override", settings, &[]);

    assert!(
        !stderr(&output).contains("is deprecated"),
        "{}",
        stderr(&output)
    );
}
