// Releasing a package that `Simple_Package` read. `Simple_Package` has no deinitializer for a
// `Load_Package`; `free_package` is the one this module adds.
//
// ```jai,no_run
// #import "Simple_Package";
// #import "Extensions/Simple_Package_Free";
//
// pack: Load_Package;
// assert(init_from_file(*pack, "assets.pack"));
// free_package(*pack);
// ```

// Frees what reading `package` allocated: its entries, its lookup table and, for a package read by
// `init_from_file` or `load_table_of_contents_only`, the bytes in `package.data`. Bytes passed to
// `init_from_memory` stay the caller's. The entries, names and payload views dangle afterwards;
// the package is empty.
free_package :: Impl.free_package;

#scope_file
Impl :: #import "internal/simple-package";
