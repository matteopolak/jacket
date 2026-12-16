// Listing a folder as sorted, relative paths, with a way to stop early and a reason when it fails.
//
// `File_Utilities` walks folders in the order the file system gives, hands out full names, cannot stop a walk, and only
// says `false` when something went wrong. Programs that print or process a tree usually want the opposite: the same
// order on every machine, paths relative to the folder they asked about, a stop once they have enough, and to know whether
// the folder was missing, was a file, or could not be read.
//
// The order is the same every time: paths are in byte order, so the files of a tree come out as `sort` in the C locale
// would put them. A folder's own entry comes right before the paths inside it, in the place those paths sort (`a.txt`
// comes before the folder `a`, because `a.txt` sorts before `a/b`). Paths use `/` on every target. Links to folders are
// listed but not entered.
//
// ```jai
// #import "File";
// #import "Extensions/Environment";
// #import "Extensions/Directory_List";
// root := tprint("%/jai-doc-directory-list", temp_directory());
// assert(make_directory_if_it_does_not_exist(tprint("%/b", root), recursive = true));
// assert(write_entire_file(tprint("%/b/two.txt", root), "2"));
// assert(write_entire_file(tprint("%/one.txt", root), "1"));
// defer {
//     file_delete(tprint("%/b/two.txt", root));
//     delete_directory(tprint("%/b", root));
//     file_delete(tprint("%/one.txt", root));
//     delete_directory(root);
// }
//
// entries, error := list_directory(root, .{ recursive = true });
// defer free_listing(entries);
// assert(error == .NONE && entries.count == 2);
// assert(entries[0] == "b/two.txt" && entries[1] == "one.txt");
//
// _, missing := list_directory(tprint("%/nothing", root));
// assert(missing == .NOT_FOUND);
// ```

#scope_file
#load "directory_list.jai";
