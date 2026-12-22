// test: only(.LINUX,.MACOS,.WINDOWS) compile_fail("BuildCpp linked output move failed (error")
// A linked file cannot replace a folder: the failure says which error the system gave, so a lock or a
// permission is told from a missing file.
#import "Basic";
B :: #import "BuildCpp";
F :: #import "File";
#import "Extensions/System";

#run,host {
    directory := output_path("portable-tests/cpp-output-folder");

    assert(F.make_directory_if_it_does_not_exist(directory, true));
    source := sprint("%/valid.c", directory);

    defer free(source);
    output := sprint("%/occupied", directory);

    defer free(output);
    // The executable is written as `occupied.exe` on Windows.
    #if OS == .WINDOWS blocker := sprint("%.exe", output);
    else blocker := copy_string(output);

    defer free(blocker);
    assert(F.write_entire_file(source, "int main(void) { return 0; }\n"));
    assert(F.make_directory_if_it_does_not_exist(blocker, true));
    assert(!B.build_cpp_executable(output, source));
}

main :: () {}

// Ours: BuildCpp failure messages
