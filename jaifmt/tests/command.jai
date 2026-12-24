// test: only(.LINUX, .MACOS, mode = .NATIVE) args("$TEMP")
// The jaifmt command as a shell runs it: which files it writes and how, and which settings it reads. The program is
// the test and, with JAIFMT_TEST_CHILD set, jaifmt itself.
#import "Basic";
#import "String";
#import "File";
POSIX :: #import "POSIX";
P :: #import "Process";
S :: #import "System";
Environment :: #import "Extensions/System";
Jaifmt :: #import,file "../main.jai";

MESSY :: "f::(){x:=1;}\n";
TIDY :: "f :: () {\n    x := 1;\n}\n";

main :: () {
    if Environment.environment_variable("JAIFMT_TEST_CHILD").count {
        Jaifmt.main();
        return;
    }

    POSIX.setenv("JAIFMT_TEST_CHILD", "1", 1);
    POSIX.setenv("JAIFMT", to_c_string(S.get_path_of_running_executable()), 1);

    arguments := get_command_line_arguments();

    defer free(arguments.data);

    root := trim_right(arguments[1], "/");

    replaces_the_file_whole(tprint("%/whole", root));
    formats_a_file_once(tprint("%/once", root));
    resolves_dots_before_settings(tprint("%/dots", root));
    reports_unreadable_input(tprint("%/input", root));
    inherits_settings(tprint("%/inherit", root));
    print("ok\n");
}

// Runs `script` with `sh` in `directory`, where `$JAIFMT` is the command.
run :: (directory: string, script: string) -> status: s32, output: string, errors: string {
    result, output, errors, timed_out := P.run_command("/bin/sh", "-c", script, working_directory = directory, capture_and_return_output = true);

    assert(result.type == .EXITED && !timed_out, "`%` did not end by itself: %", script, result);

    return result.exit_code, output, errors;
}

expect :: (directory: string, script: string, status: s32, output := "") {
    got, text, errors := run(directory, script);

    assert(got == status && text == output, "`%` exits with % and prints \"%\"\n%", script, got, text, errors);
}

put :: (directory: string, name: string, text: string) {
    path := tprint("%/%", directory, name);

    assert(make_directory_if_it_does_not_exist(path_strip_filename(path), recursive = true), "%", path);
    assert(write_entire_file(path, text), "%", path);
}

expect_file :: (directory: string, name: string, text: string) {
    found, ok := read_entire_file(tprint("%/%", directory, name));

    assert(ok && found == text, "% holds \"%\"", name, found);
}

// A write that cannot finish leaves the old text. One that does keeps the permissions and a symbolic link, and is a new
// file: another hard link to the old one still has the old text.
replaces_the_file_whole :: (directory: string) {
    builder: String_Builder;

    for 1..400 print_to_builder(*builder, "value_%::%;\n", it, it);

    big := builder_to_string(*builder);

    put(directory, "full/big.jai", big);
    // The file size limit stops the write part way, as a full disk does.
    expect(directory, "trap '' XFSZ; ulimit -f 1; \"$JAIFMT\" full/big.jai", 2);
    expect_file(directory, "full/big.jai", big);
    expect(directory, "ls -A full", 0, "big.jai\n");

    put(directory, "real/a.jai", MESSY);
    expect(directory, "chmod 640 real/a.jai && ln real/a.jai old.jai && ln -s real/a.jai link.jai", 0);
    expect(directory, "\"$JAIFMT\" link.jai", 0);
    expect_file(directory, "real/a.jai", TIDY);
    expect_file(directory, "old.jai", MESSY);
    expect(directory, "test -L link.jai && ls -l real/a.jai | cut -c1-10", 0, "-rw-r-----\n");

    // A read-only file is not written, though its folder would allow the replacement. The superuser may write any file.
    put(directory, "locked.jai", MESSY);

    if run(directory, "chmod 444 locked.jai; test -w locked.jai") != 0 {
        expect(directory, "\"$JAIFMT\" locked.jai", 2);
        expect_file(directory, "locked.jai", MESSY);
    }
}

// Two workers must not hold one file, whatever names it was given by.
formats_a_file_once :: (directory: string) {
    put(directory, "src/a.jai", MESSY);
    put(directory, "src/b.jai", MESSY);
    expect(directory, "ln -s src/a.jai link.jai", 0);
    expect(directory, "\"$JAIFMT\" --check src src/a.jai ./src/a.jai link.jai \"$PWD/src\"", 1, "src/a.jai:1\nsrc/b.jai:1\n");
}

// The settings are those of the folder a path leads to, not of a folder it only passes through.
resolves_dots_before_settings :: (directory: string) {
    put(directory, "a/jacket.toml", "[format]\nindent-width = 2\nignore = [\"gen\"]\n");
    put(directory, "a/gen/b.jai", MESSY);
    put(directory, "x.jai", MESSY);
    put(directory, "other/jacket.toml", "[format]\nindent-width = 3\n");
    put(directory, "other/deep/c.jai", MESSY);
    put(directory, "other/y.jai", MESSY);
    expect(directory, "cd a && \"$JAIFMT\" ../x.jai", 0);
    expect_file(directory, "x.jai", TIDY);
    expect(directory, "cd a && \"$JAIFMT\" --is-ignored ./gen/b.jai", 0);
    // `..` after a link to a folder is the parent of the folder the link leads to, as for every program.
    expect(directory, "cd a && ln -s ../other/deep link && \"$JAIFMT\" link/../y.jai", 0);
    expect_file(directory, "other/y.jai", "f :: () {\n   x := 1;\n}\n");
}

// Input that stops on an error is not the whole text, so nothing is printed. Reading a folder is such an error.
reports_unreadable_input :: (directory: string) {
    put(directory, "a.jai", MESSY);
    expect(directory, "\"$JAIFMT\" --stdin < a.jai", 0, TIDY);

    status, output, errors := run(directory, "\"$JAIFMT\" --stdin < .");

    assert(status == 2 && !output.count, "exits with % and prints \"%\"", status, output);
    assert(begins_with(errors, "error: could not read standard input"), errors);
}

// A key the nearest jacket.toml leaves out comes from the files above it, for a file and for `--stdin` in its folder.
inherits_settings :: (directory: string) {
    indented :: (width: int) -> string {
        builder: String_Builder;

        append(*builder, "f :: () {\n");
        for 1..width append(*builder, " ");

        append(*builder, "x := 1;\n}\n");

        return builder_to_string(*builder,, temp);
    }

    check :: (directory: string, folder: string, width: int) {
        put(directory, tprint("%/a.jai", folder), MESSY);
        expect(directory, tprint("cd % && \"$JAIFMT\" --stdin < a.jai", folder), 0, indented(width));
        expect(directory, tprint("\"$JAIFMT\" %/a.jai", folder), 0);
        expect_file(directory, tprint("%/a.jai", folder), indented(width));
    }

    put(directory, "jacket.toml", "[format]\nindent-width = 3\n");
    put(directory, "nested/jacket.toml", "[format]\nmax-width = 90\n");
    check(directory, "nested/src", 3);

    // A workspace's shared settings are nearer to a member than those of the files above it.
    put(directory, "space/jacket.toml", "[workspace]\nmembers = [\"libs/*\"]\n[workspace.format]\nindent-width = 2\n");
    put(directory, "space/libs/plain/jacket.toml", "[package]\nname = \"Plain\"\n");
    put(directory, "space/libs/own/jacket.toml", "[format]\nindent-width = 5\n");
    put(directory, "space/other/jacket.toml", "[package]\nname = \"Other\"\n");
    check(directory, "space", 2);
    check(directory, "space/libs/plain", 2);
    check(directory, "space/libs/own", 5);
    check(directory, "space/other", 3);

    // An ignore list is the member's own, or the shared one read from the member's folder.
    put(directory, "space/jacket.toml", "[workspace]\nmembers = [\"libs/*\"]\n[workspace.format]\nignore = [\"gen\"]\n");
    put(directory, "space/libs/own/jacket.toml", "[format]\nignore = [\"own\"]\n");

    for string.["plain/gen", "plain/own", "own/gen", "own/own"] put(directory, tprint("space/libs/%/b.jai", it), MESSY);

    expect(directory, "\"$JAIFMT\" --check space/libs/*/*/b.jai", 1, "space/libs/own/gen/b.jai:1\nspace/libs/plain/own/b.jai:1\n");

    // A wrong value is reported where it was written.
    put(directory, "nested/deep/jacket.toml", "");
    put(directory, "nested/jacket.toml", "\n[format]\nindent-width = 99\n");
    put(directory, "nested/deep/a.jai", MESSY);

    status, _, errors := run(directory, "\"$JAIFMT\" nested/deep/a.jai");

    assert(status == 2 && begins_with(errors, "error: in `nested/jacket.toml`, line 3: indent-width must be"), errors);
}

//= stdout
//| ok
