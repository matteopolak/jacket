// Frees what reading `package` allocated: its entries, its lookup table and, for a package read by
// `init_from_file`, the bytes in `package.data`. Bytes passed to `init_from_memory` stay the caller's.
// The entries, names and payload views dangle afterwards; the package is empty.
//
// ```jai,no_run
// #import "Simple_Package";
// #import "Extensions/Archive";
//
// pack: Load_Package;
// assert(init_from_file(*pack, "assets.pack"));
// free_package(*pack);
// ```
free_package :: (package: *Packages.Load_Package) {
    HT.deinit(*package.lookup);
    array_free(package.entries);

    if package.owns_data free(package.data.data);

    package.* = .{};
}

#scope_file
#import "Basic";
Packages :: #import "Simple_Package";
HT :: #import "Hash_Table";
