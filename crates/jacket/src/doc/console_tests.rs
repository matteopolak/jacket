use super::*;

#[test]
fn a_block_is_commands_each_followed_by_its_output() {
    let md = "# Title\n\n```console cwd=../examples/x\n$ jacket test\n  PASS one\n\n$ cat a.txt\nhi\n```\n";
    let blocks = blocks(md).unwrap();

    assert_eq!(blocks.len(), 1);
    let b = &blocks[0];

    assert_eq!((b.line, b.cwd.as_deref()), (3, Some("../examples/x")));
    assert_eq!(
        b.runs,
        vec![
            Run {
                command: "jacket test".into(),
                output: "  PASS one".into(),
            },
            Run {
                command: "cat a.txt".into(),
                output: "hi".into(),
            },
        ]
    );
    assert_eq!(
        &md[b.body.clone()],
        "$ jacket test\n  PASS one\n\n$ cat a.txt\nhi\n"
    );
}

#[test]
fn other_fences_are_not_console_blocks() {
    assert!(
        blocks("```sh\n$ jacket test\n```\n```text\nout\n```\n")
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_block_must_start_with_a_command_and_take_only_cwd_and_cache() {
    let err = blocks("\n```console\noutput first\n```\n").unwrap_err();

    assert!(
        err.starts_with("line 2: a console block starts with a command"),
        "{err}"
    );
    assert!(blocks("```console cwd=x cache\n$ x\n```\n").unwrap()[0].cache);
    assert_eq!(
        blocks("```console world=../w\n$ x\n```\n").unwrap()[0]
            .world
            .as_deref(),
        Some("../w")
    );
    let err = blocks("```console,shell=bash\n$ x\n```\n").unwrap_err();

    assert!(
        err.contains("unknown console setting `shell=bash`"),
        "{err}"
    );
}

#[test]
fn the_text_of_a_block_round_trips() {
    let text = "$ jacket test\n  PASS one\n$ cat a\n";

    assert_eq!(body(&runs(text).unwrap()), text);
}

#[test]
fn commands_split_like_a_shell_but_without_one() {
    assert_eq!(
        words("jacket test --exact 'slugifies/A--B,a-b' \"two words\"").unwrap(),
        [
            "jacket",
            "test",
            "--exact",
            "slugifies/A--B,a-b",
            "two words"
        ]
    );
    assert_eq!(words("jacket test ''").unwrap(), ["jacket", "test", ""]);
    assert!(
        words("jacket test | head")
            .unwrap_err()
            .contains("without a shell")
    );
    assert!(words("jacket 'open").unwrap_err().contains("unclosed"));
}

#[test]
fn escapes_are_stripped_and_times_masked() {
    assert_eq!(strip("\x1b[1;32m+\x1b[0m one"), "+ one");
    assert_eq!(
        normal("  + a    12 ms  \r\n+ built debug [unoptimized] in 0.32 s\n\n"),
        "  + a    [time]\n+ built debug [unoptimized] in [time]"
    );
    assert_ne!(normal("got 1"), normal("got 2"));
    assert_ne!(normal("Took 0.3 days"), normal("Took 0.4 days"));
}

#[test]
fn headers_keep_only_their_name_and_phase_rows_are_left_out() {
    assert_eq!(
        normal(
            "> hello  aarch64-apple-darwin . jaic 0.45.0\n  toolchain          custom stdlib\n  front end            330 ms   43%\n  codegen               53 ms    7%  cranelift 0.134.4 . 8 threads\n    lower               6.4 ms    1%\n  output             target/out/hello\n+ built debug in 0.7 s"
        ),
        "> hello  [machine]\n  output             target/out/hello\n+ built debug in [time]"
    );
    assert_eq!(
        normal("\u{276f} hello  x86_64-unknown-linux-gnu \u{b7} jaic 0.46.0"),
        normal("> hello  aarch64-apple-darwin . jaic 0.45.0").replace('>', "\u{276f}")
    );
    assert_ne!(normal("> a  x"), normal("> b  x"));
}

#[test]
fn rows_of_workspaces_are_left_out_whatever_they_are_called() {
    assert_eq!(
        normal(
            "> several  x\n  server               12 ms   26%\n    compile-time code   9.5 ms   17%\n  parse                 1 ms   <1%\n  check               0.31 s   10%\n  output             bin/server\n+ built debug in 0.7 s"
        ),
        "> several  [machine]\n  output             bin/server\n+ built debug in [time]"
    );
    assert_eq!(normal("  took 12 ms"), "  took [time]");
}

#[test]
fn the_rows_of_grouped_builds_are_left_out_at_any_depth() {
    assert_eq!(
        normal(
            "> hello  x\n  build.jai                 14 ms   19%  build script\n    compile                5.3 ms    7%\n  Program                  60 ms   81%\n    codegen                5.2 ms    7%  llvm\n      lower                1.2 ms    2%\n  unaccounted             30 ms    2%\n  output                 bin/hello\n+ built debug in 0.7 s"
        ),
        "> hello  [machine]\n  output                 bin/hello\n+ built debug in [time]"
    );
}

#[test]
fn the_slowest_tests_list_is_left_out() {
    assert_eq!(
        normal("  + a  1.2 s\nslowest:\n     1.143s a\n    12.000s b\n+ 1 passed in 1.2 s"),
        "  + a  [time]\n+ 1 passed in [time]"
    );
}

#[test]
fn colours_become_spans_and_nothing_is_guessed() {
    assert_eq!(
        ansi_html("\x1b[1;32m    PASS\x1b[0m a <b>"),
        "<span class=\"ansi-bold ansi-green\">    PASS</span> a &lt;b&gt;"
    );
    assert_eq!(
        ansi_html("\x1b[2m28 |\x1b[0m x \x1b[91mE\x1b[39m"),
        "<span class=\"ansi-dim\">28 |</span> x <span class=\"ansi-bright-red\">E</span>"
    );
    // Text that looks like a status is plain unless the program coloured it.
    assert_eq!(ansi_html("FAIL error"), "FAIL error");
}

/// A guide with one block that runs `cat` in a folder beside it.
fn guide(dir: &Path, shown: &str) -> PathBuf {
    std::fs::create_dir_all(dir.join("ex")).unwrap();
    std::fs::write(dir.join("ex/a.txt"), "\x1b[31mred\x1b[0m\n").unwrap();
    let path = dir.join("guide.md");

    std::fs::write(
        &path,
        format!("Intro\n\n```console cwd=ex\n$ cat a.txt\n{shown}\n```\n"),
    )
    .unwrap();
    path
}

fn tools() -> Tools<'static> {
    Tools {
        jacket: Path::new("jacket"),
        jaic: Path::new("jaic"),
    }
}

#[test]
fn a_changed_output_fails_with_a_diff_and_accept_writes_it_and_its_colours() {
    let dir = test_support::TempDir::new("doc-console");
    let path = guide(&dir, "blue");
    let problems = check(&path, "guide.md", &tools(), false).unwrap();

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].starts_with("guide.md:3: `cat a.txt` printed something else:"),
        "{}",
        problems[0]
    );
    assert!(problems[0].contains("-blue\n+red\n"), "{}", problems[0]);

    assert!(check(&path, "guide.md", &tools(), true).unwrap().is_empty());
    let md = std::fs::read_to_string(&path).unwrap();

    assert_eq!(md, "Intro\n\n```console cwd=ex\n$ cat a.txt\nred\n```\n");
    let capture = std::fs::read_to_string(capture_path(&path)).unwrap();

    assert!(capture.contains(r"\u001b[31mred\u001b[0m"), "{capture}");
    assert!(
        check(&path, "guide.md", &tools(), false)
            .unwrap()
            .is_empty()
    );

    let html = rendered(&path, &md);

    assert_eq!(
        html.get("$ cat a.txt\nred\n").map(String::as_str),
        Some("<span class=\"prompt\">$ </span>cat a.txt\n<span class=\"ansi-red\">red</span>")
    );
}

#[test]
fn a_cached_block_is_not_run_while_its_capture_matches() {
    let dir = test_support::TempDir::new("doc-console");
    let path = dir.join("guide.md");

    std::fs::create_dir_all(dir.join("ex")).unwrap();
    std::fs::write(dir.join("ex/a.txt"), "\x1b[31mred\x1b[0m\n").unwrap();
    std::fs::write(&path, "```console cwd=ex cache\n$ cat a.txt\nred\n```\n").unwrap();
    assert!(check(&path, "guide.md", &tools(), true).unwrap().is_empty());
    let capture = std::fs::read_to_string(capture_path(&path)).unwrap();

    // What the command prints now no longer matters: the capture stands for it.
    std::fs::write(dir.join("ex/a.txt"), "blue\n").unwrap();
    assert!(
        check(&path, "guide.md", &tools(), false)
            .unwrap()
            .is_empty()
    );
    assert!(check(&path, "guide.md", &tools(), true).unwrap().is_empty());
    assert_eq!(
        std::fs::read_to_string(capture_path(&path)).unwrap(),
        capture
    );

    // Edited text has no capture, so the command runs again.
    std::fs::write(&path, "```console cwd=ex cache\n$ cat a.txt\nred!\n```\n").unwrap();
    let problems = check(&path, "guide.md", &tools(), false).unwrap();

    assert!(problems[0].contains("-red!\n+blue\n"), "{problems:?}");
}

#[test]
fn matching_text_without_its_colours_fails_until_accepted() {
    let dir = test_support::TempDir::new("doc-console");
    let path = guide(&dir, "red");
    let problems = check(&path, "guide.md", &tools(), false).unwrap();

    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("colours in"), "{}", problems[0]);
    assert!(rendered(&path, &std::fs::read_to_string(&path).unwrap()).is_empty());
}

#[test]
fn a_capture_whose_colours_changed_is_stale_until_accepted() {
    let dir = test_support::TempDir::new("doc-console");
    let path = guide(&dir, "red");

    assert!(check(&path, "guide.md", &tools(), true).unwrap().is_empty());
    // The same text in another colour: the capture no longer shows what the command prints.
    std::fs::write(dir.join("ex/a.txt"), "\x1b[1;36mred\x1b[0m\n").unwrap();
    let problems = check(&path, "guide.md", &tools(), false).unwrap();

    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("colours in"), "{}", problems[0]);
    assert!(check(&path, "guide.md", &tools(), true).unwrap().is_empty());
    let capture = std::fs::read_to_string(capture_path(&path)).unwrap();

    assert!(capture.contains(r"\u001b[1;36mred"), "{capture}");
    assert!(
        check(&path, "guide.md", &tools(), false)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_capture_without_blocks_is_stale_and_accept_removes_it() {
    let dir = test_support::TempDir::new("doc-console");
    let path = dir.join("guide.md");

    std::fs::write(&path, "No blocks.\n").unwrap();
    std::fs::write(capture_path(&path), "{\"blocks\": []}\n").unwrap();
    assert_eq!(check(&path, "guide.md", &tools(), false).unwrap().len(), 1);
    assert!(check(&path, "guide.md", &tools(), true).unwrap().is_empty());
    assert!(!capture_path(&path).exists());
}

/// A block that runs `script` with `sh` standing in for `jacket`.
#[cfg(unix)]
fn shell_block(script: &str) -> Block {
    Block {
        line: 1,
        cwd: None,
        cache: false,
        fails: false,
        warns: false,
        world: None,
        seed: Vec::new(),
        svg: None,
        body: 0..0,
        runs: vec![Run {
            command: format!("jacket -c '{script}'"),
            output: String::new(),
        }],
    }
}

#[cfg(unix)]
#[test]
fn files_a_block_makes_are_removed_and_changing_one_is_an_error() {
    let dir = test_support::TempDir::new("doc-console");

    std::fs::write(dir.join("keep.txt"), "x").unwrap();
    let sh = Tools {
        jacket: Path::new("/bin/sh"),
        ..tools()
    };
    let block = shell_block(
        "mkdir -p made/inner && echo y > made/inner/new.txt && echo out && echo err >&2",
    );
    let runs = run_block(&block, &dir, None, &sh).unwrap();

    assert_eq!(runs[0].output, "out\nerr");
    assert!(!dir.join("made").exists());
    assert!(dir.join("keep.txt").exists());

    let err = run_block(&shell_block("echo more >> keep.txt"), &dir, None, &sh).unwrap_err();

    assert!(
        err.contains("keep.txt; a console block must leave its folder as it found it"),
        "{err}"
    );
}

#[cfg(unix)]
#[test]
fn a_command_finds_the_jacket_that_runs_it_on_its_path() {
    let dir = test_support::TempDir::new("doc-console");
    let sh = Tools {
        jacket: Path::new("/bin/sh"),
        ..tools()
    };
    let out = run_command("jacket -c 'echo $PATH'", &dir, &sh, &[])
        .unwrap()
        .text;

    assert!(out.starts_with("/bin:"), "{out}");
}

#[test]
fn only_jacket_jaic_and_cat_run() {
    let dir = test_support::TempDir::new("doc-console");
    let err = run_command("rm -rf x", &dir, &tools(), &[]).unwrap_err();

    assert!(
        err.contains("console blocks run `jacket`, `jaic` and `cat`"),
        "{err}"
    );
}

#[cfg(unix)]
#[test]
fn every_block_runs_as_on_a_utf8_terminal() {
    let dir = test_support::TempDir::new("doc-console");
    let block = shell_block(
        "echo layout=$JAIC_DIAGNOSTICS locale=$LC_ALL,$LANG term=$TERM ctype=${LC_CTYPE-unset}",
    );

    assert_eq!(
        run_block(&block, &dir, None, &sh_tools()).unwrap()[0].output,
        "layout=unicode locale=en_US.UTF-8,en_US.UTF-8 term=xterm-256color ctype=unset"
    );
}

#[test]
fn a_block_has_no_unicode_setting_since_every_block_is_unicode() {
    let err = blocks("```console unicode\n$ jacket x\n```\n").unwrap_err();

    assert!(err.contains("unknown console setting `unicode`"), "{err}");
    assert!(blocks("```console svg=a\n$ jacket x\n```\n").is_ok());
}

#[test]
fn a_shown_version_is_the_running_one_without_running_anything_again() {
    let now = env!("CARGO_PKG_VERSION");

    assert_eq!(
        current("\x1b[2maarch64 · jaic 0.0.1\x1b[0m"),
        format!("\x1b[2maarch64 · jaic {now}\x1b[0m")
    );
    assert_eq!(current("cranelift 0.0.1"), "cranelift 0.0.1");

    let dir = test_support::TempDir::new("doc-console");
    let path = dir.join("guide.md");

    std::fs::create_dir_all(dir.join("ex")).unwrap();
    std::fs::write(dir.join("ex/a.txt"), format!("jaic {now}\n")).unwrap();
    std::fs::write(
        &path,
        format!("```console cwd=ex svg=shot cache\n$ cat a.txt\njaic {now}\n```\n"),
    )
    .unwrap();
    assert!(check(&path, "guide.md", &tools(), true).unwrap().is_empty());

    // Made by other tools: the guide and the capture show an old version. The command would
    // print something else now, which shows that it is not run.
    for file in [path.clone(), capture_path(&path)] {
        let old = std::fs::read_to_string(&file)
            .unwrap()
            .replace(now, "0.0.1");

        std::fs::write(file, old).unwrap();
    }

    std::fs::write(dir.join("ex/a.txt"), "other\n").unwrap();
    let md = std::fs::read_to_string(&path).unwrap();
    let html = rendered(&path, &md);

    assert!(html.values().all(|h| h.contains(now)), "{html:?}");

    let problems = check(&path, "guide.md", &tools(), false).unwrap();

    assert!(problems[0].contains("jaic version"), "{problems:?}");
    assert!(check(&path, "guide.md", &tools(), true).unwrap().is_empty());
    assert!(
        check(&path, "guide.md", &tools(), false)
            .unwrap()
            .is_empty()
    );
    assert!(std::fs::read_to_string(&path).unwrap().contains(now));
    assert!(
        std::fs::read_to_string(path.with_file_name("shot.svg"))
            .unwrap()
            .contains(now)
    );
}

#[test]
fn a_toolchain_row_of_a_checkout_is_an_error_not_a_capture() {
    for row in [
        "  toolchain              stdlib from checkout",
        "  toolchain              custom stdlib (JAIC_STDLIB)",
        "  toolchain              stdlib from checkout, development build",
        "  toolchain              development build",
    ] {
        let err =
            reject_checkout_toolchain("jacket build", &format!("> hello\n{row}\n")).unwrap_err();

        assert!(err.contains("must not run against a checkout"), "{err}");
    }

    // The row as the commands print it, with colour.
    let coloured = "> hello\n  \x1b[2mtoolchain         \x1b[0m stdlib from checkout\n";

    assert!(reject_checkout_toolchain("jacket build", coloured).is_err());
    // An installed jacket has no such row, and another toolchain row is not this one.
    assert!(reject_checkout_toolchain("jacket build", "> hello\n  front end  1 ms\n").is_ok());
    assert!(reject_checkout_toolchain("jacket build", "  toolchain   override: x\n").is_ok());
}

#[cfg(unix)]
#[test]
fn the_programs_run_from_a_folder_laid_out_like_an_installation() {
    let dir = test_support::TempDir::new("doc-console-install");

    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::create_dir_all(dir.join("lib/stdlib")).unwrap();
    std::fs::write(dir.join("bin/jacket"), "").unwrap();
    std::fs::write(dir.join("bin/jaic"), "").unwrap();
    std::fs::write(dir.join("bin/libx.dylib"), "").unwrap();
    std::fs::write(dir.join("bin/other"), "").unwrap();
    std::fs::write(dir.join("bin/jailint"), "").unwrap();

    let installed = Installed::stage(
        &dir.join("bin/jacket"),
        &dir.join("bin/jaic"),
        &dir.join("lib/stdlib"),
    )
    .unwrap();
    let folder = installed.jacket.parent().unwrap().to_path_buf();

    // Both programs and their libraries are in one folder with `stdlib/` beside them.
    assert_eq!(installed.jaic.parent(), Some(folder.as_path()));
    assert!(folder.join("libx.dylib").exists());
    assert!(folder.join("jailint").exists());
    assert!(!folder.join("other").exists());
    assert!(folder.join("stdlib").is_dir());
    assert_eq!(installed.tools().jacket, installed.jacket);

    drop(installed);

    assert!(!folder.exists());
}

#[test]
fn a_tool_that_is_not_installed_is_an_error_naming_how_to_build_it() {
    let said = crate::tools::not_installed("jailint", "jacket lint");
    let err = reject_missing_tool("jacket lint", &format!("error: {said}\n")).unwrap_err();

    assert!(
        err.contains("needs `jailint`") && err.contains("cargo build --release -p jailint"),
        "{err}"
    );

    let err = reject_missing_tool(
        "jacket fmt",
        &crate::tools::not_installed("jaifmt", "jacket fmt"),
    )
    .unwrap_err();

    assert!(err.contains("jaic jaifmt/main.jai -O2"), "{err}");
    assert!(reject_missing_tool("jacket lint", "+ linted 1 file").is_ok());
}

#[cfg(unix)]
fn sh_tools() -> Tools<'static> {
    Tools {
        jacket: Path::new("/bin/sh"),
        ..tools()
    }
}

#[cfg(unix)]
#[test]
fn a_failing_command_is_an_error_unless_the_block_says_it_fails() {
    let dir = test_support::TempDir::new("doc-console");
    let mut block = shell_block("echo nope; exit 3");
    let err = run_block(&block, &dir, None, &sh_tools()).unwrap_err();

    assert!(
        err.contains("failed") && err.contains("`fails`") && err.contains("nope"),
        "{err}"
    );

    block.fails = true;
    assert_eq!(
        run_block(&block, &dir, None, &sh_tools()).unwrap()[0].output,
        "nope"
    );

    // A failed verdict counts even when the exit status is 0.
    let verdict = shell_block("echo x failed in front end");

    assert!(run_block(&verdict, &dir, None, &sh_tools()).is_err());
}

#[cfg(unix)]
#[test]
fn a_block_that_says_it_fails_or_warns_must_show_one() {
    let dir = test_support::TempDir::new("doc-console");
    let mut block = shell_block("echo fine");

    block.fails = true;
    let err = run_block(&block, &dir, None, &sh_tools()).unwrap_err();

    assert!(
        err.contains("`fails`") && err.contains("none of its commands failed"),
        "{err}"
    );

    block.fails = false;
    block.warns = true;
    let err = run_block(&block, &dir, None, &sh_tools()).unwrap_err();

    assert!(err.contains("`warns`"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_warning_is_an_error_unless_the_block_says_it_warns() {
    let dir = test_support::TempDir::new("doc-console");

    for line in [
        "warning[unused]: `x` is never used",
        "a.jai:1:2: warning[unused]: x",
        "\\033[1;33mwarning\\033[0m: careful",
    ] {
        let mut block = shell_block(&format!("printf \"{line}\\n\""));
        let err = run_block(&block, &dir, None, &sh_tools()).unwrap_err();

        assert!(err.contains("printed a warning"), "{line}: {err}");

        block.warns = true;
        assert!(run_block(&block, &dir, None, &sh_tools()).is_ok(), "{line}");
    }

    let quiet = shell_block("echo no warnings here, only a warning[x] in prose");

    assert!(run_block(&quiet, &dir, None, &sh_tools()).is_ok());
}

#[test]
fn fails_and_warns_are_block_settings() {
    let parsed = blocks("```console fails warns\n$ jacket x\n```\n").unwrap();

    assert!(parsed[0].fails && parsed[0].warns);
    assert!(!blocks("```console\n$ jacket x\n```\n").unwrap()[0].fails);
}

#[test]
fn a_cached_block_is_held_to_what_it_declares_by_its_text() {
    let parse = |info: &str, output: &str| {
        let md = format!("```console {info}\n$ jacket x\n{output}\n```\n");

        blocks(&md).unwrap().remove(0)
    };
    let failure = "x 1 benchmark in 7 s  1 error\nerror: too slow";
    let warning = "warning[unused]: x";

    assert!(declared_matches_text(&parse("cache", "fine")).is_ok());
    assert!(declared_matches_text(&parse("cache", failure)).is_err());
    assert!(declared_matches_text(&parse("cache fails", failure)).is_ok());
    assert!(declared_matches_text(&parse("cache", warning)).is_err());
    assert!(declared_matches_text(&parse("cache warns", warning)).is_ok());
    // A failing command may print nothing that says so.
    assert!(declared_matches_text(&parse("cache fails", "fine")).is_ok());
}

#[test]
fn seed_names_a_file_to_place_in_the_blocks_folder() {
    let parsed = blocks(
        "```console cwd=a seed=../shared.json:target/x/main.json seed=b.txt:c.txt\n$ x\n```\n",
    )
    .unwrap();

    assert_eq!(
        parsed[0].seed,
        vec![
            ("../shared.json".to_owned(), "target/x/main.json".to_owned()),
            ("b.txt".to_owned(), "c.txt".to_owned())
        ]
    );
    let err = blocks("```console seed=only-one-path\n$ x\n```\n").unwrap_err();

    assert!(err.contains("`seed=FROM:TO`"), "{err}");
}

#[test]
fn a_seeded_file_is_there_for_the_commands_and_gone_afterwards() {
    let dir = test_support::TempDir::new("doc-console-seed");

    std::fs::create_dir_all(dir.join("ex")).unwrap();
    std::fs::write(dir.join("shared.txt"), "once\n").unwrap();
    let path = dir.join("guide.md");

    std::fs::write(
        &path,
        "```console cwd=ex seed=shared.txt:made/deep/copy.txt\n$ cat made/deep/copy.txt\nonce\n```\n",
    )
    .unwrap();

    // Accepting writes the capture; the second run compares the output the seed made possible.
    assert!(check(&path, "guide.md", &tools(), true).unwrap().is_empty());
    let problems = check(&path, "guide.md", &tools(), false).unwrap();

    assert!(problems.is_empty(), "{problems:?}");
    assert!(
        !dir.join("ex/made").exists(),
        "the seeded folders are removed"
    );
    assert!(dir.join("shared.txt").exists(), "the source stays");

    let missing = dir.join("missing.md");

    std::fs::write(
        &missing,
        "```console cwd=ex seed=nothing.txt:copy.txt\n$ cat copy.txt\nx\n```\n",
    )
    .unwrap();
    let err = check(&missing, "missing.md", &tools(), false).unwrap_err();

    assert!(err.contains("nothing.txt"), "{err}");
    assert!(!dir.join("ex/copy.txt").exists());
}

#[test]
fn tests_match_in_whatever_order_they_finish() {
    let first = "> calc  x\n  + adds  12 ms\n  + doc: calc#1  9 ms\n+ 2 passed in 0.1 s";
    let second = "> calc  x\n  + doc: calc#1  8 ms\n  + adds  11 ms\n+ 2 passed in 0.1 s";

    assert_eq!(normal(first), normal(second));
    assert_ne!(normal(first), normal(&second.replace("+ adds", "x adds")));
    assert_ne!(normal(first), normal(&second.replace("adds", "adds_two")));

    // Lines that are not results stay where they are.
    assert_ne!(normal("  one\n  two"), normal("  two\n  one"));

    let green = |text: &str| text.replace("  + ", "  \x1b[32m+\x1b[0m ");

    assert_eq!(colours(&green(first)), colours(&green(second)));
    assert_ne!(
        colours(&green(first)),
        colours(&green(second).replacen("[32m", "[31m", 1))
    );
}
