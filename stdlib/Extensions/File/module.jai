// Files, folders and paths in one module.
//
// Everything a program does with the file system is here: whole-file reads and writes that replace atomically, streams
// with seek, cut and sync, metadata, copying, moving and removing, sorted listings and walks, paths as text, temporary
// files and folders that clean up, memory mapping, the program's standard input as a stream, and single key presses. Code that imports this module never needs `File`,
// `File_Utilities` or an `Extensions` file helper next to it.
//
// A few rules hold throughout:
//
// - A call that can fail returns an `Fs_Failure`: the kind of failure (`error`), the system's own number (`code`) and
//   the path. `failed` tells whether it holds one, and `describe` writes it as a line. Nothing is logged.
// - Paths are UTF-8 and use `/`. On Windows `\` is accepted in input; output uses `/`.
// - Writing a whole file replaces it atomically unless you ask otherwise, so a reader finds the old content or the new,
//   never half of each.
// - Strings and arrays that a call allocates come from `context.allocator` and have a `free_` partner, except where the
//   doc says "temporary storage".
//
// ```jai
// #import "Extensions/File";
//
// folder := make_temp_dir("jai-doc-file-");
// defer remove_temp_dir(*folder);
//
// path := join(folder.path, "notes.txt");
// assert(!failed(write_text(path, "first line\nsecond line\n")));
//
// text, failure := read_text(path);
// defer free(text);
// assert(!failed(failure) && text == "first line\nsecond line\n");
// assert(stem(path) == "notes" && extension(path) == "txt");
// ```

#scope_file
#import "Basic";

#load "types.jai";
#load "paths.jai";
#load "streams.jai";
#load "operations.jai";
#load "listing.jai";
#load "temp.jai";
#load "mapping.jai";
#load "glob.jai";
#load "places.jai";

#if OS == .WINDOWS {
    #load "backend-windows.jai";
} else {
    #load "backend-posix.jai";
}

#if OS == .WASM || OS == .ANDROID {
    start_key_input :: () #expand {
        #assert false "start_key_input needs a terminal: Linux, macOS, Windows or iOS.";
    }
} else {
    #load "keys.jai";

    #if OS == .WINDOWS {
        #load "keys-windows.jai";
    } else {
        #load "keys-posix.jai";
    }
}
