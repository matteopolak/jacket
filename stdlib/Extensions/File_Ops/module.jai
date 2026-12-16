// File operations that `File` leaves out: cutting a file to a length, forcing its bytes to the device, and replacing a
// file by renaming another over it.
//
// These are what a program needs to survive a crash or a power cut. `file_write` only hands bytes to the system and
// `file_flush` only makes other readers see them; `file_sync` is what asks the device to keep them. A change to a whole
// file is safest as a new file synced to the device and then moved over the old one with `replace_file`, so a reader
// finds the old content or the new, never half of each.
//
// ```jai
// #import "File";
// #import "Extensions/Environment";
// #import "Extensions/File_Ops";
// path := tprint("%/jai-doc-file-ops.txt", temp_directory());
// beside := tprint("%.new", path);
// defer file_delete(path);
//
// file, ok := file_open(beside, for_writing = true);
// assert(ok && file_write(*file, "new content"));
// assert(file_sync(file)); // on the device before the name changes
// file_close(*file);
// assert(replace_file(beside, path));
//
// text, read_ok := read_entire_file(path);
// assert(read_ok && text == "new content");
// free(text);
// ```

#scope_file
#load "file_ops.jai";
