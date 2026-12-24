// test: only(.LINUX,.MACOS,.WINDOWS) compile_fail
#import "Basic";
B :: #import "BuildCpp";
F :: #import "File";
#import "Extensions/System";

#run,host {
    directory := output_path("portable-tests/cpp-missing-tool");

    assert(F.make_directory_if_it_does_not_exist(directory, true));
    source := sprint("%/valid.c", directory);

    defer free(source);
    output := sprint("%/old", directory);

    defer free(output);
    assert(F.write_entire_file(source, "int main(void) { return 0; }\n"));
    context.logger = quiet; // `create_process` words the reason as each system does.
    assert(!B.build_cpp_executable(output, source, compiler_executable_path = "/missing-portable-c-compiler"));
}

quiet :: (message: string, data: *void, info: Log_Info) {}

main :: () {}

//= stderr
//| tool.jai:19:13: error[metaprogram-report]: BuildCpp tool failed (/missing-portable-c-compiler): -1
//|         assert(!B.build_cpp_executable(output, source, compiler_executable_path = "/missing-portable-c-compiler"));
//|                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
//| tool.jai:7:1: note: while running compile-time code started here
//|     #run,host {
//|     ^^^^
//|
