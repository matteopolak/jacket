# Simple_Package

`#import "Extensions/Simple_Package"` adds `free_package` for `Simple_Package`'s `Load_Package`, which has no deinitializer of its own.

```jai
#import "Simple_Package";
#import "Extensions/Simple_Package";

pack: Load_Package;
assert(init_from_file(*pack, "assets.pack"));
free_package(*pack);
```

## What `free_package` releases

- `free_package` releases the entries, the lookup table and, for a package read by `init_from_file` or `load_table_of_contents_only`, the file bytes in `package.data`. Afterwards the package is empty.
- Bytes handed to `init_from_memory` stay the caller's: the reader records that it did not allocate them (`owns_data`).
- Entry names and payload views point into `package.data`, so they dangle after the call.

## What it relies on

`Simple_Package` and `internal/simple-package`.

## Changing it

- The implementation is `free_package` in `stdlib/internal/simple-package/read.jai`. `Extensions/Simple_Package` only exports it, because `Simple_Package` lists exactly the names its spec records (`tools/portable/portable_data/api_inventory.py` checks that).
- `Load_Package.owns_data` is set by the readers in the same folder; a new reader that allocates `data` must set it.
