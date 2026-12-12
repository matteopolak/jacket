// jaifmt for the browser playground. The page adds this file to the workspace next to the user's
// files and runs it with `engine.play(files, "__jaifmt__.jai")`. It formats `/workspace/<TARGET>`
// with the nearest `jacket.toml` (its `[format]` table) between the target's directory and
// `/workspace`, prints the formatted text to stdout and exits 0. On an error it
// prints `jaifmt: ...` to stderr, prints nothing to stdout and exits 1. The page replaces the
// TARGET line to format another file. See docs/tools/jaifmt.md.

TARGET :: "main.jai";

main :: () {
    path := tprint("%/%", WORKSPACE, TARGET);
    source, read_ok := read_entire_file(path, log_errors = false);

    if !read_ok fail("%: cannot read the file", TARGET);

    directory := parent_directory(path);
    config, file, failure_config_ok := find_config(directory, read_config_file, WORKSPACE);
    config_ok := failure_config_ok.kind == .NONE;
    config_error := error_text(failure_config_ok);

    if !config_ok fail("%: %", file, config_error);

    formatted, failure_ok := format_source(source, config);
    ok := failure_ok.kind == .NONE;
    error := error_text(failure_ok);

    if !ok fail("%:%", TARGET, error);

    write_string(formatted);
}

#scope_file

#import "Basic";
#import "File";
#import "Extensions/Jai_Format";

WORKSPACE :: "/workspace";

// Prints `jaifmt: ` and the message to stderr and exits 1.
fail :: (format: string, args: ..Any) {
    print("jaifmt: %\n", tprint(format, ..args), to_standard_error = true);
    exit(1);
}

read_config_file :: (path: string) -> string, bool {
    return read_entire_file(path, log_errors = false);
}
