// test: only(.LINUX,.MACOS,.WINDOWS) compile_fail
#import "Basic";
B :: #import "BuildCpp";
F :: #import "File";
#import "Extensions/System";

#run,host {
    directory := output_path("portable-tests/cpp-wrong-target");

    assert(F.make_directory_if_it_does_not_exist(directory, true));
    source := sprint("%/valid.c", directory);

    defer free(source);
    output := sprint("%/wrong", directory);

    defer free(output);
    assert(F.write_entire_file(source, "int main(void) { return 0; }\n"));
    #if OS == .MACOS triple :: "x86_64-unknown-linux-gnu";
    else triple :: "arm64-apple-macos11";
    flags := string.["-target", triple];

    assert(!B.build_cpp_executable(output, source, compiler_executable_path = "clang", extra = flags));
}

main :: () {}

//= stderr
//| target.jai:22:13: error[metaprogram-report]: BuildCpp object target validation failed
//|         assert(!B.build_cpp_executable(output, source, compiler_executable_path = "clang", extra = flags));
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| target.jai:7:1: note: while running compile-time code started here
//|     #run,host {
//|     ^^^^^^^^^^^
//|
