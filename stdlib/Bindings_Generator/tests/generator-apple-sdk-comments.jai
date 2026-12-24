// test: only(.LINUX,.MACOS)
// The comments of a header inside an Apple SDK, a folder with `SDKSettings.json`, are left out unless
// `keep_apple_sdk_comments` is set. A header outside it keeps its own, and both keep every declaration.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

PLACES :: string.["before a macro", "after a macro", "inside a macro", "before a cast", "before a record", "before a member", "after a member", "after a bit field", "before an enum", "after a value", "before a value", "before a function", "after a parameter"];

generate :: (keep: bool) -> string {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/apple-sdk/other.h", #filepath));
    defer array_free(options.source_files);
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.strip_flags = 0;
    options.keep_apple_sdk_comments = keep;
    builder := B.generate_bindings(options);

    defer free_buffers(*builder);

    return builder_to_string(*builder);
}

main :: () {
    for keep: bool.[false, true] {
        text := generate(keep);

        defer free(text);

        for PLACES {
            assert(contains(text, tprint("Kept %", it)), "a comment outside the SDK is kept: %\n%", it, text);
            assert(contains(text, tprint("Theirs %", it)) == keep, "a comment of the SDK, kept is %: %\n%", keep, it, text);
        }

        for string.["SDK", "OTHER"] {
            assert(contains(text, tprint("%_LIMIT :: 12;", it)), text);
            assert(contains(text, tprint("(%_LIMIT - 4)", it)) && !contains(text, tprint("(%_Count)", it)), "a cast after a comment is converted:\n%", text);
            assert(contains(text, tprint("%_Point :: struct", it)), text);
            assert(contains(text, tprint("%_open :: (", it)), text);
        }
    }
}

// Ours: which headers' comments the generator copies
//= exit 0
