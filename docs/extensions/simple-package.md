# Simple_Package

`#import "Extensions/Simple_Package"` adds `free_package` for `Simple_Package`'s `Load_Package`, which has no deinitializer. It depends on `Simple_Package` and `internal/simple-package`.

```jai
#import "Simple_Package";
#import "Extensions/Simple_Package";

pack: Load_Package;
assert(init_from_file(*pack, "assets.pack"));
free_package(*pack);
```

## What `free_package` releases

- It releases the entries and the lookup table, and leaves the package empty.
- For a package read by `init_from_file` or `load_table_of_contents_only`, it also releases the file bytes in `package.data`.
- Bytes handed to `init_from_memory` stay yours; the reader records that it did not allocate them (`owns_data`).

Entry names and payload views point into `package.data` and dangle after the call.

## Changing it

- `free_package` is implemented in `stdlib/internal/simple-package/read.jai`. `Extensions/Simple_Package` only exports it, because `Simple_Package` lists exactly the names its spec records (`tools/portable/portable_data/api_inventory.py` checks that).
- The readers in the same folder set `Load_Package.owns_data`. A new reader that allocates `data` must set it.
