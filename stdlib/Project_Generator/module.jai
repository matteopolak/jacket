// Writes a Visual Studio solution for a program, so its sources can be browsed and its build started from the
// IDE.
//
// Feed the compiler's messages to `process_message`, or call `build` with a source file to run the whole
// build. When the build completes it writes a solution, a C++ project, its filters and the per-user debugger
// settings into the current directory, leaving files whose contents are unchanged alone.
//
// The project builds by running `build_cmd` with `build_args`; the debugger settings use `debug_command`,
// `working_directory` and `run_arguments`.

// The settings of the build and the files collected so far. Set the fields before the build completes.
// Sources: [@jblow-stream-2023-08-21-compiler, 1:38:47], [@jblow-stream-2020-12-03-compiler-bug-fixin-maybe-string-surgery, 3:49:21], [@jblow-stream-2020-12-03-programming-compiler-improvementing-also-chai, 3:52:33]
Project_Generator: struct {
    project_name := "";
    output_directory := "";
    debug_command := "";
    working_directory := "";
    run_arguments := "";
    build_cmd := PG_COMPILER;
    build_args := "";
    module_path := #filepath;
    project_files: [..] string;

    reset :: () {
        pg_reset();
    }
    add_file :: (file: string, take_ownership: bool) {
        pg_add(file, take_ownership);
    }
    add_file :: (path: string, file: string) {
        pg_add(PG_String.join(path, "/", file), true);
    }
    process_message :: (message: *PG_Compiler.Message) {
        pg_message(message);
    }
    build :: (file: string) {
        pg_build(file);
    }
    intercept_messages :: (w: Workspace) {
        pg_intercept(w);
    }
}

#scope_module
using #import "Basic";
PG_Compiler :: #import "Compiler";
PG_String :: #import "String";
PG_File :: #import "File";
PG_System :: #import "System";
PG_Sort :: #import "Sort";
Digest :: #import "Extensions/Digest";
#load "project-collection.jai";
#load "project-documents.jai";

// The compiler building the program, which the project's build command runs on the build machine.
PG_COMPILER :: #run,host PG_System.get_path_of_running_executable();
