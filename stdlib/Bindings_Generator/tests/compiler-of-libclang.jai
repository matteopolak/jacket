// test: only(.LINUX,.MACOS)
// The system include directories come from the clang installed with the libclang that parses, whatever `clang` is
// first on PATH: the built-in headers of two versions do not work together.
#import "Basic";
#import "File_Utilities";
#import "String";
BG :: #import "Bindings_Generator";

main :: () {
    library := BG.gp_libclang_file();
    compiler := BG.gp_compiler_path();
    folder := path_strip_filename(library);
    install := path_strip_filename(slice(folder, 0, folder.count - 1));

    // By name, so that a `lib` that is a link does not lead to another install.
    assert(!contains(compiler, ".."), "%", compiler);
    assert(begins_with(compiler, install), "% is not in the install of %", compiler, library);
    assert(file_exists(compiler), "there is no %", compiler);
    print("compiler of libclang passed\n");
}

// Ours: the compiler asked for include directories
//= exit 0
