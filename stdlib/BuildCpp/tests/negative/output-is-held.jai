// test: only(.WINDOWS) compile_fail("open in another process")
// A move onto a file that is open with no sharing fails: the failure names the file as held, which is
// how a scanner or a running program shows up.
#import "Basic";
C :: #import "Compiler";
B :: #import "BuildCpp";
F :: #import "File";
W :: #import "Windows";
Wide :: #import "Windows_Utf8";
#import "Extensions/System";

hold_and_build :: () {
    directory := output_path("portable-tests/cpp-output-held");

    assert(F.make_directory_if_it_does_not_exist(directory, true));
    source := sprint("%/valid.c", directory);

    defer free(source);
    output := sprint("%/occupied", directory);

    defer free(output);
    blocker := sprint("%.exe", output);

    defer free(blocker);
    assert(F.write_entire_file(source, "int main(void) { return 0; }\n"));
    assert(F.write_entire_file(blocker, "held"));
    wide, converted := Wide.utf8_to_wide(blocker);

    defer free(wide);
    assert(converted);
    handle := W.CreateFileW(wide, W.GENERIC_READ, 0, null, W.OPEN_EXISTING, 0, null);

    assert(handle != W.INVALID_HANDLE_VALUE);
    defer W.CloseHandle(handle);
    assert(!B.build_cpp_executable(output, source));
}

WINDOWS_HOST :: #run,host -> bool {
    return OS == .WINDOWS;
};

#if WINDOWS_HOST {
    #run hold_and_build();
} else {
    // `--check-only --os windows` on another system cannot hold a file as Windows does.
    #run C.compiler_report("no Windows host: only there can a file be shown to be open in another process");
}

main :: () {}

// Ours: BuildCpp failure messages
