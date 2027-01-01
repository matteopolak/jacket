// A source formatter for Jai: indentation, spacing, brace placement and blank lines. It is text
// in, text out, with no file access of its own. [format_source] formats, [parse_config] reads the
// `[format]` section of a `jacket.toml`, and [find_config] finds the right one for a file.
//
// ```jai
// text := "main::()  {\nx:=1;\n}\n";
// formatted, error := format_source(text);
// assert(error.kind == .NONE);
// assert(formatted == "main :: () {\n    x := 1;\n}\n");
// ```
//
// Formatting never changes the token stream. The result is lexed again and compared with the
// input, and on any difference `format_source` fails instead of returning text.

// Where an opening brace goes.
Brace_Style :: enum u8 {
    SAME_LINE; // `if x\n{` becomes `if x {`, and `}\nelse` becomes `} else`
    PRESERVE;
}

// The formatter's settings, which are the keys of the `[format]` table in `jacket.toml`. The
// defaults are what you get with no config. Lines are never rewrapped; `max_width` is the
// widest line a list is joined onto, and what [count_long_lines] counts.
//
// ```jai
// config: Format_Config;
// config.indent_width = 2;
// formatted, error := format_source("main :: () {\nx := 1;\n}\n", config);
// assert(error.kind == .NONE && formatted == "main :: () {\n  x := 1;\n}\n");
// ```
Format_Config :: struct @Toml(default, rename_all="kebab-case") {
    indent_width := 4; @Toml(range(1, 16), message="indent-width must be an integer from 1 to 16")
    case_indent := -1; @Toml(range(0, 16), message="case-indent must be an integer from 0 to 16") // `case` lines inside `if x == {`; -1: indent_width
    case_body_indent := -1; @Toml(range(0, 16), message="case-body-indent must be an integer from 0 to 16") // statements under a `case`; -1: indent_width
    max_blank_lines := 2; @Toml(range(0, 100), message="max-blank-lines must be an integer from 0 to 100")
    max_width := 100; @Toml(range(10, 10000), message="max-width must be an integer from 10 to 10000") // a list is joined onto one line only if it fits; lines are never rewrapped
    brace_style := Brace_Style.SAME_LINE; @Toml(message="brace-style must be \"same_line\" or \"preserve\"")
    blank_lines_between_items := true; @Toml(message="blank-lines-between-items must be true or false") // a blank line around multi-line file-level items and import groups
    blank_line_after_declarations := false; @Toml(message="blank-line-after-declarations must be true or false") // in code blocks: a blank line after a run of declarations
    blank_lines_around_blocks := false; @Toml(message="blank-lines-around-blocks must be true or false") // in code blocks: a blank line before and after statements with a block body
    blank_line_between_cases := false; @Toml(message="blank-line-between-cases must be true or false") // in a switch: a blank line before a `case` that follows a multi-line arm
    blank_line_before_comments := false; @Toml(message="blank-line-before-comments must be true or false") // in code blocks: a blank line above a comment that follows code
    blank_line_after_guards := false; @Toml(message="blank-line-after-guards must be true or false") // in code blocks: a blank line after a one-line `if`, `for` or `while`
    blank_line_before_return := false; @Toml(message="blank-line-before-return must be true or false") // in code blocks: a blank line above a `return`
    format_doc_examples := true; @Toml(message="format-doc-examples must be true or false") // format the ```jai blocks in `//` comments
    ignore: [..] string; @Toml(message="ignore must be an array of quoted globs") // globs relative to `root`, for is_ignored
    doc_format: [..] Doc_Setting; @Toml(skip) // `[doc.format]`: overrides for the examples in doc comments, in file order
    root: string; @Toml(skip) // directory of the config file; set by whoever read it
}

// One `[doc.format]` key and its value as written in the TOML file.
Doc_Setting :: struct {
    key: string;
    value: string;
}

// The config file the command-line tool looks for, upward from each file (its `[format]` section).
JACKET_CONFIG_FILE_NAME :: "jacket.toml";

// What went wrong. `.NONE` is success.
Format_Error_Kind :: enum u8 {
    NONE;
    SYNTAX; // the text does not lex, or its brackets do not balance
    TOO_DEEP; // brackets nest past the limit the compiler also refuses
    RANGE; // the byte range is outside the text
    INTERNAL; // formatting would have changed the token stream; no text is returned
    CONFIG; // a `[format]` setting is unknown or has a bad value
}

// The outcome of formatting or reading a config. `message` is in temporary storage until the next
// reset; the value owns nothing. `line` and `column` are 1-based and 0 when the error has no
// position; for `.CONFIG`, `line` is the line of the config text.
Format_Error :: struct {
    kind: Format_Error_Kind;
    message: string;
    line: int;
    column: int;
}

// One line describing `error`, led by its position as `line:column:` for source text or `line N:`
// for a config.
//
// ```jai
// _, error := format_source("f :: () {");
// assert(error.kind != .NONE && error_text(error).count > 0);
// ```
error_text :: (error: Format_Error) -> string {
    if error.kind == .NONE return "no error";

    if error.kind == .CONFIG && error.line > 0 return tprint("line %: %", error.line, error.message);

    if error.line > 0 return tprint("%:%: %", error.line, error.column, error.message);

    return error.message;
}

// Formats Jai source. On success the result is newly allocated (free it with `free`); on failure
// it is empty and `error` says why, with its position when it points at the input: text that
// does not lex, unbalanced brackets, or the internal token check.
//
// ```jai
// formatted, error := format_source("f::(a:int)->int{return a;}\n");
//
// assert(error.kind == .NONE);
// assert(formatted == "f :: (a: int) -> int {\n    return a;\n}\n");
//
// _, error = format_source("f :: () {");
// assert(error.kind == .SYNTAX);
// ```
format_source :: (text: string, config := Format_Config.{}) -> string, Format_Error {
    formatted := format_text(text, config);
    if !formatted.ok return "", formatted.error;
    return formatted.output, .{};
}

// Formats only the top-level statements that the byte range `from` to `to` touches, and returns
// the whole text with everything outside them untouched. The range snaps outward to whole
// statements (and to the lines they share with their neighbours); an empty range selects the
// statement it sits in, and a range that touches none, or sits after a `// jaifmt: off`, changes
// nothing. A range outside the text is `.RANGE`.
//
// ```jai
// text := "a::1;\nb  ::  2;\nc  ::  3;\n";
// formatted, error := format_range(text, 8, 8);
// assert(error.kind == .NONE && formatted == "a::1;\nb :: 2;\nc  ::  3;\n");
// ```
format_range :: (text: string, from: s64, to: s64, config := Format_Config.{}) -> string, Format_Error {
    formatted := format_range_text(text, from, to, config);
    if !formatted.ok return "", formatted.error;
    return formatted.output, .{};
} @TempAllocates(1)

// Parses a complete TOML 1.1 jacket.toml and consumes its `[format]`/`[doc.format]` settings.
// Other tables are validated and ignored; without a `[format]` section the result is the default config. Bad values are `.CONFIG` errors
// with the line, and so is an unknown key, with the nearest known one named.
//
// ```jai
// config, error := parse_config("[format]\nindent-width = 2\nbrace-style = \"preserve\"\n");
// assert(error.kind == .NONE);
// assert(config.indent_width == 2 && config.brace_style == .PRESERVE);
// ```
parse_config :: (text: string) -> Format_Config, Format_Error {
    config: Format_Config;
    error := parse_config_into(text, *config);
    return config, error;
}

// Sets one setting from `key=value`, the value written as in the TOML file (`4`, `true`,
// `"preserve"`): how a caller that already resolved the settings passes them on. A key written
// `doc.format.name` is a `[doc.format]` override. Unlike the file
// parser, a key the formatter does not have is an error.
//
// ```jai
// config: Format_Config;
// error := apply_setting(*config, "indent-width=8");
//
// assert(error.kind == .NONE && config.indent_width == 8);
// error = apply_setting(*config, "colour=red");
// assert(error.kind == .CONFIG);
// ```
apply_setting :: (config: *Format_Config, assignment: string) -> Format_Error {
    split := find_index_from_left(assignment, #char "=");
    if split < 0 return .{ kind = .CONFIG, message = tprint("`%` is not key=value", assignment) };

    key := trim(slice(assignment, 0, split));
    value := trim(slice(assignment, split + 1, assignment.count - split - 1));

    if begins_with(key, "doc.format.") {
        name := slice(key, 11, key.count - 11);
        if !is_doc_format_key(name) return .{ kind = .CONFIG, message = tprint("unknown setting `%`", key) };

        return apply_doc_key(config, name, value, 0);
    }

    if !is_format_key(key) return .{ kind = .CONFIG, message = tprint("unknown setting `%`", key) };

    return apply_setting_text(config, key, value, 0);
}

// Whether `before` and `after` are the same program as far as the compiler can tell: the same
// tokens, comments and the line breaks and adjacency the parser depends on. `format_source`
// already checks its own output with this.
//
// ```jai
// assert(tokens_equivalent("x:=1;", "x := 1;"));
// assert(!tokens_equivalent("x := 1;", "x := 2;"));
// ```
tokens_equivalent :: (before: string, after: string) -> bool {
    equivalent, _ := check_equivalent(before, after);
    return equivalent;
}

// Is `path` ignored by `config.ignore`? Globs are relative to `config.root`: `*` and `?` stay
// within a path component, `**` crosses components, and a matched directory covers its contents.
//
// ```jai
// config, _ := parse_config("[format]\nignore = [\"vendor\", \"**/generated_*.jai\"]\n");
// config.root = "/project";
// assert(is_ignored(config, "/project/vendor/lib/a.jai"));
// assert(is_ignored(config, "/project/src/deep/generated_x.jai"));
// assert(!is_ignored(config, "/project/src/main.jai"));
// ```
is_ignored :: (config: Format_Config, path: string) -> bool {
    return config_ignores(config, path);
}

// Whether the glob `pattern` matches the path `text`, with the rules of [is_ignored].
//
// ```jai
// assert(glob_match("src/*.jai", "src/a.jai"));
// assert(!glob_match("src/*.jai", "src/deep/a.jai"));
// assert(glob_match("**/a.jai", "src/deep/a.jai"));
// ```
glob_match :: (pattern: string, text: string) -> bool {
    return glob_path_match(pattern, text);
}

// Reads the file at `path` for [find_config]: its text, and whether it could be read.
Format_File_Reader :: #type (path: string) -> text: string, ok: bool;

// The settings for files in `directory`: the `[format]` and `[doc.format]` of the nearest jacket.toml
// in it or one of its parents (up to and including `stop`; "" goes to the top), with `read`
// supplying file contents. A key that file does not set comes from the `[workspace.format]` of the
// workspace it is a member of, then from the next file above it, and so on. The `ignore` of a file
// above names paths and stays with that file; the one of a workspace applies to each member, relative
// to the member. With no such file the result is the defaults. `file` is the nearest `jacket.toml`, or
// "" for the defaults, and `config.root` is its directory. When a file cannot be parsed or holds a
// wrong setting, the error is `.CONFIG` and `file` is the one that holds it.
//
// ```jai
// reader :: (path: string) -> string, bool {
//     if path == "/project/jacket.toml" return "[format]\nindent-width = 2\n", true;
//     return "", false;
// }
//
// config, file, error := find_config("/project/src", reader);
//
// assert(error.kind == .NONE && file == "/project/jacket.toml" && config.indent_width == 2);
// ```
find_config :: (directory: string, read: Format_File_Reader, stop := "") -> config: Format_Config, file: string, Format_Error {
    current := directory;
    directories: [..] string;
    texts: [..] string;

    for 1..directory.count + 1 {
        candidate := tprint("%/%", ifx current == "/" then "" else current, JACKET_CONFIG_FILE_NAME);
        text, found := read(candidate);

        if found {
            array_add(*directories, current);
            array_add(*texts, text);
        }

        if current == stop break;

        parent := parent_directory(current);
        if !parent.count || parent == current break;

        current = parent;
    }

    if !texts.count return .{}, "", .{};

    nearest := tprint("%/%", ifx directories[0] == "/" then "" else directories[0], JACKET_CONFIG_FILE_NAME);
    config, error := parse_config(texts[0]);
    config.root = copy_string(directories[0]);

    if error.kind != .NONE || (texts.count == 1 && !contains(texts[0], "workspace")) return config, nearest, error;

    inherited, index, inherited_error := inherited_config(directories, texts, read);

    if inherited_error.kind != .NONE return config, tprint("%/%", ifx directories[index] == "/" then "" else directories[index], JACKET_CONFIG_FILE_NAME), inherited_error;

    inherited.root = config.root;

    return inherited, nearest, .{};
}

// `a/b/c` -> `a/b`; `/a` -> `/`; `a` -> "".
//
// ```jai
// assert(parent_directory("a/b/c") == "a/b");
// assert(parent_directory("/a") == "/");
// ```
parent_directory :: (path: string) -> string {
    end := path.count;
    while end > 1 && path[end - 1] == #char "/" end -= 1;

    slash := find_index_from_right(slice(path, 0, end), #char "/");
    if slash < 0 return "";
    if slash == 0 return "/";

    return slice(path, 0, slash);
}

// Lines in `text` longer than `max_width` code points.
//
// ```jai
// assert(count_long_lines("short\na much longer line\n", 10) == 1);
// ```
count_long_lines :: (text: string, max_width: int) -> int {
    return long_line_count(text, max_width);
}

#scope_module

#import "Basic";
#import "String";
Toml :: #import "Extensions/Toml";
Reflect :: #import "Extensions/Reflect";

#load "lexer.jai";
#load "config.jai";
#load "format.jai";
#load "headers.jai";
#load "range.jai";
