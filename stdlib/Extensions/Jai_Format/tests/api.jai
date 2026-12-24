// Jai_Format's public API on in-memory text, as the browser playground's Format button uses it:
// parse a config, format, refuse malformed input, and check token equivalence. Prints "ok".

#import "Basic";
#import "String";
#import "Extensions/Jai_Format";

// `f :: () { { ... } }` with `depth` blocks in all.
nested_blocks :: (depth: int) -> string {
    builder: String_Builder;

    append(*builder, "f :: () ");
    for 1..depth append(*builder, "{ ");
    for 1..depth append(*builder, "}");

    append(*builder, "\n");

    return builder_to_string(*builder,, temp);
}

SOURCE :: #string JAI
main :: ()
{
  x:=add(1,2);
  if x>2 {
  print("big\n");
  }
}
JAI

EXPECTED_TWO_SPACES :: #string JAI
main :: () {
  x := add(1, 2);
  if x > 2 {
    print("big\n");
  }
}
JAI

main :: () {
    // Defaults: 4 spaces, braces on the same line.
    formatted, failure_ok := format_source(SOURCE);
    ok := failure_ok.kind == .NONE;
    error := error_text(failure_ok);

    assert(ok, error);
    assert(begins_with(formatted, "main :: () {\n    x := add(1, 2);\n"), formatted);
    again, failure_again_ok := format_source(formatted);
    again_ok := failure_again_ok.kind == .NONE;

    assert(again_ok && again == formatted);
    assert(tokens_equivalent(SOURCE, formatted), "the formatted text has other tokens");

    // A no-break space right after a name ends it, as before a token.
    spaced, spaced_failure := format_source("main :: () {\n    z\xc2\xa0:= 1;\n}\n");

    assert(spaced_failure.kind == .NONE && spaced == "main :: () {\n    z := 1;\n}\n", spaced);

    config, failure_config_ok := parse_config("[format]\nindent-width = 2 # browser setting\n");
    config_ok := failure_config_ok.kind == .NONE;
    config_error := error_text(failure_config_ok);

    assert(config_ok, config_error);
    two, failure_two_ok := format_source(SOURCE, config);
    two_ok := failure_two_ok.kind == .NONE;

    assert(two_ok && two == EXPECTED_TWO_SPACES, two);

    _, failure_bad_ok := parse_config("[format]\nindent-width = wide\n");
    bad_ok := failure_bad_ok.kind == .NONE;
    bad_error := error_text(failure_bad_ok);

    assert(!bad_ok && bad_error == "line 2: invalid number", bad_error);

    refused, failure_refused_ok := format_source("f :: () { x := (1; }\n");
    refused_ok := failure_refused_ok.kind == .NONE;
    refused_error := error_text(failure_refused_ok);

    assert(!refused_ok && refused == "" && contains(refused_error, "unbalanced"), refused_error);

    // Input nested past the compiler's limit is refused, not formatted by recursing without bound.
    refused_deep, failure_refused_deep_ok := format_source(nested_blocks(1100));
    refused_deep_ok := failure_refused_deep_ok.kind == .NONE;
    refused_deep_error := error_text(failure_refused_deep_ok);

    assert(!refused_deep_ok && refused_deep == "" && contains(refused_deep_error, "nested too deeply"), refused_deep_error);

    _, failure_shallow_ok := format_source(nested_blocks(900));
    shallow_ok := failure_shallow_ok.kind == .NONE;
    shallow_error := error_text(failure_shallow_ok);

    assert(shallow_ok, shallow_error);

    assert(count_long_lines("short\nthis line is long\n", 10) == 1);

    // The nearest jacket.toml above a directory, found through the caller's file reader.
    found, file, failure_found_ok := find_config("/proj/src/deep", memory_files);
    found_ok := failure_found_ok.kind == .NONE;

    assert(found_ok && file == "/proj/jacket.toml" && found.indent_width == 3 && found.root == "/proj");

    _, stopped_file, failure_stopped_ok := find_config("/proj/src/deep", memory_files, "/proj/src");
    stopped_ok := failure_stopped_ok.kind == .NONE;

    assert(stopped_ok && stopped_file == "");

    _, broken_file, failure_broken_ok := find_config("/bad/x", memory_files);
    broken_ok := failure_broken_ok.kind == .NONE;
    broken_error := error_text(failure_broken_ok);

    assert(!broken_ok && broken_file == "/bad/jacket.toml" && begins_with(broken_error, "line 2:"), broken_error);
    assert(failure_broken_ok.kind == .CONFIG && failure_broken_ok.line == 2);

    // A file takes the `[format]` and `[doc.format]` keys it does not set from the files above it.
    nested, nested_file, failure_nested := find_config("/proj/sub/deep", memory_files);

    assert(failure_nested.kind == .NONE && nested_file == "/proj/sub/jacket.toml" && nested.root == "/proj/sub");
    assert(nested.indent_width == 8 && nested.max_width == 90 && nested.ignore.count == 0);

    alone, _, failure_alone := find_config("/proj/sub/deep", memory_files, "/proj/sub");

    assert(failure_alone.kind == .NONE && alone.indent_width == 8 && alone.max_width != 90);

    // A member of a workspace takes `[workspace.format]` before the files above, and the root takes its own.
    member, _, failure_member := find_config("/space/libs/a/src", memory_files);

    assert(failure_member.kind == .NONE && member.root == "/space/libs/a" && member.indent_width == 2 && member.max_width == 70);
    assert(member.doc_format.count == 1 && member.doc_format[0].value == "50");
    assert(member.ignore.count == 1 && member.ignore[0] == "shared", "the shared list applies to every member");

    root, _, failure_root := find_config("/space", memory_files);

    assert(failure_root.kind == .NONE && root.indent_width == 6 && root.max_width == 70);

    // A folder the member list does not name, or a checkout of its own that a `*` matches, is no member.
    for string.["/space/tool", "/space/libs/deep/er", "/space/libs/cloned"] {
        stranger, _, failure_stranger := find_config(it, memory_files);

        assert(failure_stranger.kind == .NONE && stranger.indent_width == 6 && stranger.max_width == 100, it);
    }

    named, _, failure_named := find_config("/space/app", memory_files);

    assert(failure_named.kind == .NONE && named.max_width == 70);

    // A wrong setting is reported in the file that holds it.
    _, wrong_file, failure_wrong := find_config("/wrong/sub", memory_files);

    assert(failure_wrong.kind == .CONFIG && wrong_file == "/wrong/jacket.toml" && failure_wrong.line == 3, "% %", wrong_file, error_text(failure_wrong));

    // Each way to fail has its kind and, where the input has one, its position.
    _, unclosed := format_source("a := 1;\nf :: () {");

    assert(unclosed.kind == .SYNTAX && unclosed.line > 0, error_text(unclosed));
    assert(begins_with(error_text(unclosed), tprint("%:%:", unclosed.line, unclosed.column)));

    _, outside := format_range("a := 1;\n", 0, 100);

    assert(outside.kind == .RANGE && outside.line == 0);

    _, deep := format_source(nested_blocks(1100));

    assert(deep.kind == .TOO_DEEP && deep.line == 1);

    unknown := apply_setting(*config, "colour=red");

    assert(unknown.kind == .CONFIG && error_text(unknown) == unknown.message);
    assert(parent_directory("/a/b/c") == "/a/b" && parent_directory("/a") == "/" && parent_directory("a") == "");

    // A range up to a float that starts with its point keeps the space between them.
    for text: string.["x :: 1.. .5;\n", "x :: a.. .B;\n", "x :: .1.. .5;\n"] {
        range_text, range_failure := format_source(text);

        assert(range_failure.kind == .NONE && range_text == text, "% -> % %", text, range_text, range_failure.message);
    }

    print("ok\n");
}

memory_files :: (path: string) -> string, bool {
    if path == "/proj/jacket.toml" return "[format]\nindent-width = 3\nmax-width = 90\nignore = [\"gen/**\"]\n", true;
    if path == "/proj/sub/jacket.toml" return "[project]\nentry = [\"a.jai\"]\n[format]\nindent-width = 8\n", true;
    if path == "/space/jacket.toml" return "[format]\nindent-width = 6\nignore = [\"own\"]\n[workspace]\nmembers = [\"libs/*\", \"./app/\"]\n[workspace.format]\nindent-width = 2\nmax-width = 70\nignore = [\"shared\"]\n[workspace.doc.format]\nmax-width = 50\n", true;
    if path == "/space/libs/a/jacket.toml" return "", true;
    if path == "/space/tool/jacket.toml" return "", true;
    if path == "/space/libs/deep/er/jacket.toml" return "", true;
    if path == "/space/libs/cloned/jacket.toml" return "", true;
    if path == "/space/libs/cloned/.git" return "gitdir: ../../.git/modules/cloned\n", true;
    if path == "/space/app/jacket.toml" return "", true;
    if path == "/space/app/.git/HEAD" return "ref: refs/heads/main\n", true;
    if path == "/wrong/jacket.toml" return "\n[format]\nindent-width = 99\n", true;
    if path == "/wrong/sub/jacket.toml" return "", true;
    if path == "/bad/jacket.toml" return "[format]\nindent-width = x\n", true;

    return "", false;
}

//= exit 0
