// Releasing a package that `Simple_Package` read. `Simple_Package` has no deinitializer for a
// `Load_Package`; `free_package` is the one this module adds.
//
// ```jai,no_run
// #import "Simple_Package";
// #import "Extensions/Simple_Package";
//
// pack: Load_Package;
// assert(init_from_file(*pack, "assets.pack"));
// free_package(*pack);
// ```

// Frees what reading `package` allocated: its entries, its lookup table and, for a package read by
// [init_from_file] or [load_table_of_contents_only], the bytes in `package.data`. Bytes passed to
// [init_from_memory] stay the caller's. The entries, names and payload views dangle afterwards;
// the package is empty.
free_package :: (package: *Load_Package) {
    HT.deinit(*package.lookup);
    B.array_free(package.entries);

    if package.owns_data B.free(package.data.data);

    package.* = .{};
}

#scope_file
#import "Simple_Package";
B :: #import "Basic";
HT :: #import "Hash_Table";
