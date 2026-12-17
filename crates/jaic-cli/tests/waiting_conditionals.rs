//! A conditional that waits for a name a metaprogram may still add is not expanded again by
//! every lookup that reaches its module, only after a declaration appears.
use std::{fs, path::Path, process::Command};

/// Procedures of the module `Waits` that `main` calls, one lookup in the module each (a second
/// program calls none, to count what the rest of the library expands on the host).
const PROCEDURES: usize = 300;

/// A module whose conditional reads a name nothing declares (a metaprogram could still add
/// it), and a program calling `PROCEDURES` of its procedures, built in a workspace a
/// metaprogram intercepts and whose `TYPECHECKED` messages it reads.
fn write_program(dir: &Path, procedures: usize) {
    let module = dir.join("modules/Waits");

    fs::create_dir_all(&module).unwrap();
    let mut text = String::from(
        "LATE_ENABLED :: #exists(LATE) && LATE;\n\n#if LATE_ENABLED {\n    extra :: 1;\n}\n\n",
    );

    for i in 0..procedures {
        text += &format!("step_{i} :: (x: s64) -> s64 {{\n    return x + {i};\n}}\n\n");
    }

    fs::write(module.join("module.jai"), text).unwrap();

    let calls: String = (0..procedures)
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
    let expansions = |procedures: usize| {
        let dir = std::env::temp_dir().join(format!(
            "waiting-conditionals-{}-{procedures}",
            std::process::id()
        ));

        write_program(&dir, procedures);
        let count = stat(&dir, "pending-expansions");

        fs::remove_dir_all(&dir).ok();
        count
    };
    let (none, all) = (expansions(0), expansions(PROCEDURES));
    let added = all.saturating_sub(none);

    // What the library expands depends on the host (85 on macOS, 309 on Linux), so the lookups'
    // share is the difference. Every call looks a name up in `Waits`, and each lookup used to expand the conditional
    // again (about 300 more expansions than a program with no calls); with the gate they add few.
    assert!(
        added < PROCEDURES as u64 / 2,
        "{added} more expansions of pending items for {PROCEDURES} lookups ({none} with none)"
    );
}
