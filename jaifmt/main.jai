// jaifmt: a token-based formatter for Jai source. See docs/tools/jaifmt.md.
//
//     jaic jaifmt/build.jai    (or: jaic jaifmt/main.jai -O2 -exe target/jaifmt)
//     jaifmt [--check] [--config file] [--verbose] [-j N] [paths...]    (no path: the project)
//     jaifmt --stdin [--config file] < in.jai > out.jai
//     jaifmt --stdin --range START:END [--config file] < in.jai > out.jai    (byte offsets)
//     jaifmt --is-ignored file [--config file]    (exit 0 ignored, 1 formatted, 2 error)
//     jaifmt --no-config [--set key=value]... paths...    (the given settings, no jacket.toml read)

#import "Basic";
#import "String";
#import "File";
#import "File_Utilities";
#import "Hash_Table";
#import "Sort";

#import "Extensions/Jai_Format";

Args :: #import "Extensions/Args";

#load "version.jai";
#load "batch.jai";

Options :: struct {
    paths: [..] string; @Arg(positional, conflicts("stdin"))
    check: bool;
    stdin: bool;
    range: string; @Arg(value="START:END", conflicts("paths", "check", "is_ignored"))
    config: string; @Arg(value="FILE")
    is_ignored: string; @Arg(value="FILE", conflicts("paths", "stdin", "check"))
    set: [..] string; @Arg(value="KEY=VALUE")
    no_config: bool;
    verbose: bool; @Arg(short="v")
    jobs: int; @Arg(short="j", value="N")
    color: Args.Color_Mode = .AUTO;
}

HELP :: Args.Help(Options).{
    version = JAIFMT_VERSION,
    about = "Formats Jai source files in place. Directories are searched recursively for *.jai files.\n\nExit status: 0 success, 1 files would change (--check), 2 errors. With --is-ignored: 0 the file is ignored by the config's ignore list, 1 it is formatted, 2 errors.",
    paths = "Files or directories to format",
    check = "Do not write; list the files that would change and exit with 1",
    stdin = "Format standard input to standard output",
    is_ignored = "Print nothing; exit 0 when FILE is ignored by the nearest config's ignore list, 1 when it is not (for editors)",
    range = "With --stdin: format only the top-level statements the byte range START:END touches and copy the rest unchanged",
    config = "Use this jacket.toml instead of the nearest one",
    set = "Set one [format] key, written as in jacket.toml (--set indent-width=2); implies --no-config",
    no_config = "Read no jacket.toml: start from the defaults, then --config and --set. Nothing is ignored, since the caller chooses the files",
    jobs = "Format this many files at once [default: the number of cores]",
    verbose = "Report every file, a summary, and lines over max-width",
    color = "Colour errors; auto means on a terminal, unless NO_COLOR is set",
};

Totals :: struct {
    checked: int;
    changed: int;
    ignored: int;
    errors: int;
    long_lines: int;
}

main :: () {
    options := Args.parse(Options, HELP);

    explicit_config: *Format_Config;

    if options.config.count {
        config, ok, message := load_config(absolute_path(options.config));
        if !ok {
            report_error(message);
            exit(2);
        }

        explicit_config = config;
    }

    if options.set.count || options.no_config {
        if !explicit_config explicit_config = New(Format_Config);

        for options.set {
            failure_ok := apply_setting(explicit_config, it);
            ok := failure_ok.kind == .NONE;
            message := error_text(failure_ok);
            if !ok fatal_usage(tprint("--set %: %", it, message));
        }
    }

    if options.is_ignored.count {
        exit(cast(s32) check_ignored(options.is_ignored, explicit_config));
    }

    if options.range.count && !options.stdin fatal_usage("--range needs --stdin", "as in `jaifmt --stdin --range 120:240 < file.jai`");

    if options.stdin {
        exit(cast(s32) format_stdin(explicit_config, options.range, options.check));
    }

    // With no path, the project: the directory of the nearest jacket.toml, else this one.
    if !options.paths.count {
        cwd := absolute_path(get_working_directory());
        project, found := nearest_config_directory(cwd);
        array_add(*options.paths, ifx found && !explicit_config then project else cwd);
    }

    files: [..] string;
    totals: Totals;

    for options.paths {
        path := absolute_path(it);
        is_dir, exists := is_directory(path);

        if !exists {
            report_error(tprint("`%` does not exist", it), "relative paths start from the current directory");
            totals.errors += 1;
            continue;
        }

        if is_dir {
            collect_files(path, explicit_config, *files, *totals);
        } else {
            config := config_for(path, explicit_config, *totals);
            if !config continue;

            if is_ignored(config.*, path) {
                totals.ignored += 1;
                continue;
            }

            array_add(*files, path);
        }
    }

    files = distinct_files(files);
    quick_sort(files, compare_strings);

    if options.jobs < 0 fatal_usage("--jobs must be at least 1");

    outcomes := NewArray(files.count, Outcome);

    for *outcomes {
        it.path = files[it_index];
        it.config = config_for(it.path, explicit_config, *totals);
        it.write = !options.check;
    }

    format_batch(outcomes, ifx options.jobs then options.jobs else default_workers());

    for outcomes {
        report_outcome(it, options, *totals);
        reset_temporary_storage();
    }

    if options.verbose {
        verb := ifx options.check then "would change" else "reformatted";
        print_error("jaifmt: % files checked, % %, % ignored, % errors", totals.checked, totals.changed, verb, totals.ignored, totals.errors);
        if totals.long_lines print_error(", % lines over max-width", totals.long_lines);
        print_error("\n");
    }

    if options.check && totals.changed {
        print_error("%help%: run again without --check to format them; each rule is described at %\n", color_on(HELP_COLOR), color_off(), RULES_URL);
    }

    if totals.errors exit(2);
    if options.check && totals.changed exit(1);

    exit(0);
}

fatal_usage :: (message: string, help := "") {
    report_error(message, help);
    exit(2);
}

// Errors go to stderr as `error: ...`, then an optional `help: ...` line.
// The formatting rules on the documentation site, one page per rule and setting.
RULES_URL :: "https://jacket.matteopolak.com/format-rules";

report_error :: (message: string, help := "") {
    print_error("%error%: %\n", color_on(ERROR_COLOR), color_off(), message);
    if help.count print_error("%help%: %\n", color_on(HELP_COLOR), color_off(), help);
}

// A formatting error from Jai_Format starts with `line:column: ` when it has a place.
report_format_error :: (path: string, error: string) {
    rest := error;
    place := 0;

    for 1..2 {
        digits := 0;
        while digits < rest.count && rest[digits] >= #char "0" && rest[digits] <= #char "9" digits += 1;
        if !digits || digits >= rest.count || rest[digits] != #char ":" break;

        place += digits + 1;
        rest = slice(rest, digits + 1, rest.count - digits - 1);
    }

    if place && begins_with(rest, " ") {
        print_error("%:% ", shown(path), slice(error, 0, place));
        report_error(slice(rest, 1, rest.count - 1), "the file was left unchanged; jaifmt formats only code whose brackets balance");
        return;
    }

    print_error("%: ", shown(path));
    report_error(error, "the file was left unchanged");
}

ERROR_COLOR :: "\e[1;31m";
HELP_COLOR :: "\e[1;36m";

color_on :: (code: string) -> string {
    return ifx Args.color_enabled(.ERROR) then code else "";
}

color_off :: () -> string {
    return ifx Args.color_enabled(.ERROR) then "\e[0m" else "";
}

print_error :: (format: string, args: ..Any) {
    print(format, ..args, to_standard_error = true);
}

// Paths are kept with forward slashes, which Windows accepts too; `C:/...` counts as absolute. `.` and `..` are gone from
// the result, so walking up from it visits the folders that really hold the file.
absolute_path :: (path: string) -> string {
    full := replace(path, "\\", "/",, temp);

    if !begins_with(full, "/") && !(full.count > 1 && full[1] == #char ":") {
        full = tprint("%/%", replace(get_working_directory(), "\\", "/",, temp), full);
    }

    parts := split(full, "/",, temp);

    for < parts {
        if it != ".." continue;

        // Up to the last `..` the file system answers, since a `..` after a symbolic link is not the name before it.
        passed := join(..array_view(parts, 0, it_index + 1), separator = "/",, temp);
        folder, ok := get_absolute_path(passed);

        if ok full = tprint("%/%", folder, join(..array_view(parts, it_index + 1), separator = "/",, temp));

        break;
    }

    return copy_string(Files.normalize(full));
}

// `path` relative to the working directory when it lies inside it, for messages.
shown :: (path: string) -> string {
    cwd := tprint("%/", replace(get_working_directory(), "\\", "/",, temp));
    if begins_with(path, cwd) return slice(path, cwd.count, path.count - cwd.count);
    return path;
}

config_for :: (path: string, explicit_config: *Format_Config, totals: *Totals) -> *Format_Config {
    if explicit_config return explicit_config;

    config, ok, message := config_for_directory(parent_directory(path));
    if !ok {
        report_error(message);
        totals.errors += 1;
        return null;
    }

    return config;
}

Walk :: struct {
    files: *[..] string;
    totals: *Totals;
    explicit_config: *Format_Config;
}

collect_files :: (directory: string, explicit_config: *Format_Config, files: *[..] string, totals: *Totals) {
    walk: Walk;
    walk.files = files;
    walk.totals = totals;
    walk.explicit_config = explicit_config;
    visitor :: (info: *File_Visit_Info, walk: *Walk) {
        if begins_with(info.short_name, ".") {
            info.descend_into_directory = false;
            return;
        }

        if !info.is_directory && !ends_with(info.short_name, ".jai") return;

        config := config_for(info.full_name, walk.explicit_config, walk.totals);
        if !config {
            info.descend_into_directory = false;
            return;
        }

        if is_ignored(config.*, info.full_name) {
            info.descend_into_directory = false;
            if !info.is_directory walk.totals.ignored += 1;
            return;
        }

        if !info.is_directory array_add(walk.files, copy_string(info.full_name));
    }

    visit_files(directory, true, *walk, visitor, visit_directories = true, follow_directory_symlinks = false);
}

// `paths` with each file once, however many paths lead to it: two workers on one file would undo each other's work. The
// file's own path is kept over a symbolic link to it, so its messages and settings are those of the file.
distinct_files :: (paths: [] string) -> [..] string {
    kept: [..] string;
    links: [..] string;
    seen: Table(string, bool);

    defer deinit(*seen);

    for paths {
        // A path the system cannot follow is kept as it is, and reading it reports why.
        file, ok := get_absolute_path(it);

        if ok && file != it {
            array_add(*links, it);
        } else if !table_contains(*seen, it) {
            table_add(*seen, it, true);
            array_add(*kept, it);
        }
    }

    for links {
        file, _ := get_absolute_path(it);

        if table_contains(*seen, file) continue;

        table_add(*seen, file, true);
        array_add(*kept, it);
    }

    return kept;
}

// Prints what happened to one file and adds it to the totals. Called in file order, so output
// does not depend on how the files were scheduled.
report_outcome :: (outcome: Outcome, options: Options, totals: *Totals) {
    path := outcome.path;

    if outcome.status == .READ_FAILED {
        report_error(tprint("could not read `%`", shown(path)), "check that the file is readable");
        totals.errors += 1;
        return;
    }

    totals.checked += 1;

    if outcome.status == .FORMAT_FAILED {
        report_format_error(path, outcome.error);
        totals.errors += 1;
        return;
    }

    totals.long_lines += outcome.long_lines;

    if options.verbose && outcome.long_lines {
        print_error("jaifmt: %: % lines over % columns (%#max-width)\n", shown(path), outcome.long_lines, outcome.config.max_width, RULES_URL);
    }

    if outcome.status == .UNCHANGED return;

    totals.changed += 1;

    if options.check {
        print("%:%\n", shown(path), outcome.diff_line);
        return;
    }

    if outcome.status == .WRITE_FAILED {
        report_error(tprint("could not write `%`", shown(path)), "check that the file and its directory are writable");
        totals.errors += 1;
        return;
    }

    if options.verbose print_error("jaifmt: formatted %\n", shown(path));
}

// The `--is-ignored` answer for one file: 0 ignored, 1 not ignored, 2 when the config is unreadable.
check_ignored :: (file: string, explicit_config: *Format_Config) -> int {
    path := absolute_path(file);
    totals: Totals;
    config := config_for(path, explicit_config, *totals);

    if !config return 2;

    return ifx is_ignored(config.*, path) then 0 else 1;
}

format_stdin :: (explicit_config: *Format_Config, range := "", check := false) -> int {
    source, read_ok := read_all_stdin();

    defer free(source);

    if !read_ok {
        report_error("could not read standard input", "nothing was formatted");
        return 2;
    }

    from, to: s64;

    if range.count {
        parts := split(range, ":");
        ok := parts.count == 2;

        if ok {
            first, first_ok := string_to_int(parts[0]);
            last, last_ok := string_to_int(parts[1]);

            from = first;
            to = last;
            ok = first_ok && last_ok && from >= 0 && to >= from;
        }

        if !ok fatal_usage(tprint("--range `%` is not START:END", range), "both are byte offsets with START <= END");
    }

    config := explicit_config;

    if !config {
        found, ok, message := config_for_directory(get_working_directory());
        if !ok {
            report_error(message);
            return 2;
        }

        config = found;
    }

    output, failure := ifx range.count then format_range(source, from, to, config.*) else format_source(source, config.*);
    if failure.kind != .NONE {
        report_format_error("<stdin>", error_text(failure));
        return 2;
    }

    if check {
        if output == source return 0;

        print_error("<stdin> is not formatted\n");
        return 1;
    }

    Args.write_output(output);

    return 0;
}

// Pipes have no length, so read in chunks until end of input. Not ok when a read fails: the text so far is not all of it.
read_all_stdin :: () -> string, ok: bool {
    input, failure := Files.standard_input();

    if Files.failed(failure) return "", false;

    builder: String_Builder;
    buffer: [65536] u8;

    while true {
        count, read_failure := Files.read(*input, buffer);

        if Files.failed(read_failure) return "", false;
        if !count break;

        append(*builder, buffer.data, count);
    }

    return builder_to_string(*builder), true;
}

// The config for files in `directory`: that of the nearest jacket.toml in it or a parent, with what
// it inherits, else the defaults. Results are cached per directory, and each jacket.toml is parsed
// once however many directories use it.
config_for_directory :: (directory: string) -> *Format_Config, ok: bool, error: string {
    for config_cache if it.directory == directory return it.config, it.ok, it.error;

    entry: Config_Cache_Entry;
    entry.directory = copy_string(directory);

    owner, found := nearest_config_directory(directory);

    if !found {
        entry.config = New(Format_Config);
        entry.ok = true;
    } else {
        for config_cache {
            if it.owner == owner {
                entry.owner = it.owner;
                entry.config = it.config;
                entry.ok = it.ok;
                entry.error = it.error;
                break;
            }
        }

        if !entry.config {
            entry.owner = copy_string(owner);
            entry.config = New(Format_Config);

            config, file, failure_ok := find_config(owner, read_config_file);
            ok := failure_ok.kind == .NONE;
            error := error_text(failure_ok);

            // Only `file` is temporary; the settings are heap copies.
            entry.config.* = config;
            entry.ok = ok;

            if !ok {
                entry.error = sprint("in `%`, %", shown(file), error);
            }
        }
    }

    array_add(*config_cache, entry);

    return entry.config, entry.ok, entry.error;
}

// The closest directory at or above `directory` that holds a jacket.toml.
nearest_config_directory :: (directory: string) -> string, bool {
    current := directory;

    while true {
        if file_exists(tprint("%/%", ifx current == "/" then "" else current, JACKET_CONFIG_FILE_NAME)) return current, true;

        parent := parent_directory(current);
        if !parent.count || parent == current break;

        current = parent;
    }

    return "", false;
}

read_config_file :: (path: string) -> string, bool {
    if !file_exists(path) return "", false;

    return read_entire_file(path, log_errors = false);
}

load_config :: (path: string) -> *Format_Config, ok: bool, error: string {
    config := New(Format_Config);
    text, read_ok := read_entire_file(path, log_errors = false);

    if !read_ok return config, false, sprint("could not read config `%`", shown(path));

    parsed, failure_ok := parse_config(text);
    ok := failure_ok.kind == .NONE;
    message := error_text(failure_ok);

    if !ok return config, false, sprint("in `%`, %", shown(path), message);

    config.* = parsed;
    config.root = copy_string(parent_directory(path));

    return config, true, "";
}

Config_Cache_Entry :: struct {
    directory: string;
    owner: string;
    config: *Format_Config;
    ok: bool;
    error: string;
}

config_cache: [..] Config_Cache_Entry;
