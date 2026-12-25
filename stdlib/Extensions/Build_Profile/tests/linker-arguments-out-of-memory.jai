// Ours: adding linker arguments with no memory for the longer list is reported
// test: should_fail("add_linker_arguments: out of memory") skip_on(.WASM, reason = "a build program runs on the host")
#import "Basic";
#import "Compiler";
B :: #import "Extensions/Build_Profile";

refuse :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    return null;
}

main :: () {
    options: Build_Options;
    refusing := Allocator.{ refuse, null };

    B.add_linker_arguments(*options, "-lm",, refusing);
}

//= stdout
