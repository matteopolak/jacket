// The runtime context is named by the language's #Context type.
copy_context :: (source: *#Context) -> *#Context {
    return source;
}

program_result :: () -> s64 {
    selected: *#Context = *context;
    if copy_context(selected) != selected return 1;
    return 0;
}

main :: () {
    exit(cast(s32) program_result());
}

#import "Basic";
// Cites: [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:44:30], [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:41:52]
