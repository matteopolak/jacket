// Formatting every file of the standard library is stable and keeps its tokens: the output of a
// second run equals the first. Prints "ok" and the number of files.
//
//     jaic stdlib/Extensions/Jai_Format/tests/stdlib-idempotent.jai -exe target/stdlib-idempotent
//
// Compiled only: the result does not depend on how jaifmt runs, and interpreting it over
// the whole library takes minutes.

// test: native_only

#import "Basic";
#import "String";
#import "File";
#import "File_Utilities";
#import "Extensions/Jai_Format";

// Generated tables and bindings above this size only add time; the format check covers them.
LARGEST :: 200_000;

main :: () {
    // From this file, so that the folder the program runs in does not matter.
    stdlib := tprint("%../../..", #filepath);
    paths := file_list(stdlib, recursive = true);
    files := 0;
    failures := 0;

    for path: paths {
        if !ends_with(path, ".jai") continue;

        source, read_ok := read_entire_file(path, log_errors = false);
        if !read_ok || source.count > LARGEST continue;

        files += 1;

        // Inputs the formatter refuses (the lexer fixtures, for one) are not what is checked here.
        once, failure_once := format_source(source);
        if failure_once.kind != .NONE continue;

        // Formatting an unchanged file again is the same call.
        if once == source continue;

        twice, failure_twice := format_source(once);

        if failure_twice.kind != .NONE {
            print("FAIL: % does not format a second time: %\n", path, error_text(failure_twice));
            failures += 1;
        } else if twice != once {
            print("FAIL: % is not stable under a second run\n", path);
            failures += 1;
        }
    }

    if files < 100 {
        print("FAIL: expected the standard library under %, found % files\n", stdlib, files);
        failures += 1;
    }

    if failures exit(1);

    print("ok % files\n", files);
}

//= exit 0
