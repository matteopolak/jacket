//! A conditional that waits for a name a metaprogram may still add is not expanded again by
//! every lookup that reaches its module, only after a declaration appears.
use std::{fs, path::Path, process::Command};

/// Procedures of the module `Waits` that `main` calls, one lookup in the module each.
const PROCEDURES: usize = 300;

/// A module whose conditional reads a name nothing declares (a metaprogram could still add
/// it), and a program calling `PROCEDURES` of its procedures, built in a workspace a
/// metaprogram intercepts and whose `TYPECHECKED` messages it reads.
fn write_program(dir: &Path) {
    let module = dir.join("modules/Waits");

    fs::create_dir_all(&module).unwrap();
    let mut text = String::from(
        "LATE_ENABLED :: #exists(LATE) && LATE;\n\n#if LATE_ENABLED {\n    extra :: 1;\n}\n\n",
    );

    for i in 0..PROCEDURES {
        text += &format!("step_{i} :: (x: s64) -> s64 {{\n    return x + {i};\n}}\n\n");
    }

    fs::write(module.join("module.jai"), text).unwrap();

    let calls: String = (0..PROCEDURES)
        .map(|i| format!("    total = step_{i}(total);\n"))
        .collect();

    fs::write(
        dir.join("main.jai"),
        format!(
            "#import \"Waits\";\n#import \"Basic\";\n\nmain :: () {{\n    total: s64;\n{calls}    print(\"%\\n\", total);\n}}\n"
        ),
    )
    .unwrap();
    write_meta(dir);
}

/// The metaprogram that builds `main.jai` in an intercepted workspace and reads its messages.
fn write_meta(dir: &Path) {
    fs::write(
        dir.join("meta.jai"),
        r#"#import "Basic";
#import "Compiler";

build :: () {
    set_build_options_dc(.{ do_output = false });

    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_type = .NO_OUTPUT;
    import_path: [..] string;

    array_add(*import_path, ..options.import_path);
    array_add(*import_path, tprint("%/modules", #filepath));
    options.import_path = import_path;
    set_build_options(options, w);

    compiler_begin_intercept(w);
    add_build_file(tprint("%/main.jai", #filepath), w);

    seen := 0;

    while true {
        message := compiler_wait_for_message();

        if message.workspace != w continue;

        if message.kind == {
            case .TYPECHECKED;
                typechecked := cast(*Message_Typechecked) message;

                for typechecked.declarations seen += 1;

            case .COMPLETE;
                break;
        }
    }

    compiler_end_intercept(w);
}

#run build();
"#,
    )
    .unwrap();
}

/// The value of the `jaic-stat: <name>` line `-timings_raw` printed building `dir/meta.jai`.
fn stat(dir: &Path, name: &str) -> u64 {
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
        .find_map(|line| line.strip_prefix(&format!("jaic-stat: {name} ")))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or_else(|| panic!("no `jaic-stat: {name}` line in {stderr}"))
}

#[test]
fn a_conditional_waiting_for_a_name_is_not_expanded_again_by_every_lookup() {
    let dir = std::env::temp_dir().join(format!("waiting-conditionals-{}", std::process::id()));

    write_program(&dir);
    let expansions = stat(&dir, "pending-expansions");

    fs::remove_dir_all(&dir).ok();
    // Every call looks a name up in `Waits`, and each lookup used to expand the conditional
    // again (357 expansions); with the gate the program's own pending items expand about 50 times.
    assert!(
        expansions < PROCEDURES as u64 / 2,
        "{expansions} expansions of pending items for {PROCEDURES} lookups"
    );
}

/// A program of `copies` instances of a polymorphic struct whose `#modify` can read the compile-time
/// type table, and a struct whose member type a waiting conditional declares: each instance asks
/// for the table, which lays the declared structs out again. Returns the struct layouts begun
/// building it (it fails, naming the type). The type is declared in the program, or in a module
/// the program imports by name, where it is a member.
fn layouts_for(copies: usize, waits: bool, in_module: bool) -> u64 {
    let dir = std::env::temp_dir().join(format!("waiting-layouts-{}-{copies}", std::process::id()));

    fs::create_dir_all(&dir).unwrap();
    let instances: String = (0..copies)
        .map(|i| format!("instance_{i}: Table_Sized({});\n", i + 1))
        .collect();

    let later = if waits {
        "#if #exists(LATE) && LATE {\n    Later :: s64;\n}"
    } else {
        "Later :: s64;"
    };

    let (declared, member) = if in_module {
        fs::create_dir_all(dir.join("modules/Late_Module")).unwrap();
        fs::write(dir.join("modules/Late_Module/module.jai"), later).unwrap();

        ("Late :: #import \"Late_Module\";".to_string(), "Late.Later")
    } else {
        (later.to_string(), "Later")
    };

    fs::write(
        dir.join("main.jai"),
        format!(
            "#import \"Compiler\";\n\n{declared}\n\nHolder :: struct {{\n    a: s64;\n    b: {member};\n}}\n\nhas_types :: () -> bool {{\n    return get_type_table().count > 0;\n}}\n\nTable_Sized :: struct(N: s64) #modify {{\n    return has_types();\n}} {{\n    items: [N] s64;\n}}\n\nwarm :: #run has_types();\n\n{instances}\nmain :: () {{\n}}\n"
        ),
    )
    .unwrap();
    write_meta(&dir);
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

    fs::remove_dir_all(&dir).ok();
    let error = if in_module {
        "has no exported member `Later`"
    } else {
        "unknown identifier `Later`"
    };

    assert_eq!(stderr.contains(error), waits, "{stderr}");
    let stat = |name: &str| -> u64 {
        stderr
            .lines()
            .find_map(|line| line.strip_prefix(&format!("jaic-stat: {name} ")))
            .and_then(|count| count.trim().parse().ok())
            .unwrap_or_else(|| panic!("no `jaic-stat: {name}` line in {stderr}"))
    };

    assert!(stat("type-table-passes") >= copies as u64, "{stderr}");
    stat("struct-layouts")
}

#[test]
fn a_struct_waiting_for_a_name_is_not_laid_out_again_by_every_type_table_pass() {
    for in_module in [false, true] {
        let waiting = layouts_for(110, true, in_module) - layouts_for(10, true, in_module);
        let settled = layouts_for(110, false, in_module) - layouts_for(10, false, in_module);

        // Every pass tries `Holder` again, and it fails the same way until a declaration appears:
        // 100 more passes add far fewer layouts than the 100 that they add when it succeeds.
        assert!(
            waiting < settled + 50,
            "100 more type table passes began {waiting} struct layouts, {settled} when the member type is declared (in a module: {in_module})"
        );
    }
}

/// Plain `#if`s of a module that wait for names nothing declares, and a program that looks `conditionals`
/// names up through that module into the next one, built in a workspace a metaprogram intercepts.
/// Returns the `-timings_raw` count called `name` (see `jaic::stats`).
fn waiting_stat(conditionals: usize, name: &str) -> u64 {
    let dir = std::env::temp_dir().join(format!(
        "waiting-plain-{}-{conditionals}",
        std::process::id()
    ));

    fs::create_dir_all(dir.join("modules/Waits")).unwrap();
    fs::create_dir_all(dir.join("modules/Other")).unwrap();
    let waits: String = (0..conditionals)
        .map(|i| format!("#if #exists(LATE_{i}) {{\n    extra_{i} :: {i};\n}}\n"))
        .collect();
    let other: String = (0..conditionals)
        .map(|i| format!("step_{i} :: (x: s64) -> s64 {{\n    return x + {i};\n}}\n"))
        .collect();
    let calls: String = (0..conditionals)
        .map(|i| format!("    total = step_{i}(total);\n"))
        .collect();

    fs::write(dir.join("modules/Waits/module.jai"), waits).unwrap();
    fs::write(dir.join("modules/Other/module.jai"), other).unwrap();
    fs::write(
        dir.join("main.jai"),
        format!(
            "#import \"Waits\";\n#import \"Other\";\n#import \"Basic\";\n\nmain :: () {{\n    total: s64;\n{calls}    print(\"%\\n\", total);\n}}\n"
        ),
    )
    .unwrap();
    write_meta(&dir);
    let count = stat(&dir, name);

    fs::remove_dir_all(&dir).ok();
    count
}

/// How many times a waiting conditional was tested for being a plain `#if`.
fn plain_checks(conditionals: usize) -> u64 {
    waiting_stat(conditionals, "plain-if-checks")
}

#[test]
fn waiting_plain_conditionals_are_not_evaluated_again_by_every_lookup() {
    let small = plain_checks(100);
    let large = plain_checks(400);

    // Four times the conditionals and lookups: testing every waiting conditional for every lookup
    // would take sixteen times the checks.
    assert!(
        large < small * 6,
        "{small} checks for 100 waiting conditionals, {large} for 400"
    );
}

#[test]
fn expanding_waiting_conditionals_one_by_one_does_not_pass_the_finished_ones_each_time() {
    let small = waiting_stat(100, "pending-items-passed");
    let large = waiting_stat(400, "pending-items-passed");

    // Each conditional is expanded when the build ends, and every lookup that expansion makes
    // passed the conditionals expanded before it: four times as many would be sixteen times the
    // passes.
    assert!(
        large < small * 6,
        "{small} passes over finished items for 100 waiting conditionals, {large} for 400"
    );
}
