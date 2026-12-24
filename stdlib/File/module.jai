// Opening, reading, writing and managing files and directories by path.
//
// A `File` is a handle from `file_open`; `read_entire_file` and `write_entire_file` do a whole file in one call, and
// `map_entire_file_start` borrows the content until `map_entire_file_end` gives it back. Names are UTF-8 paths, with `/` as separator on every target (Windows
// accepts `\` as well). Every procedure reports failure by its result and does not stop the program. Memory a procedure
// returns comes from `context.allocator` and the caller frees it. Walking directories, copying and metadata are in
// `File_Utilities`.
//
// ```jai
// Files :: #import "Extensions/File";
// folder := Files.make_temp_dir("jai-doc-");
// defer Files.remove_temp_dir(*folder);
// base := folder.path;
// path := tprint("%/jai-doc-file-module.txt", base);
// defer file_delete(path);
//
// assert(write_entire_file(path, "hello\n"));
// text, ok := read_entire_file(path);
// assert(ok && text == "hello\n");
// free(text);
// ```

#scope_file
#load "file.jai";
