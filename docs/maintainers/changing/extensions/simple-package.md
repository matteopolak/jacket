# Changing Simple_Package

Notes for changing the code behind [Simple_Package](../../../extensions/simple-package.md).

- `free_package` is implemented in `stdlib/Simple_Package/read.jai`. `Extensions/Simple_Package` only exports it, because `Simple_Package` lists only the names it exports.
- The readers in the same folder set `Load_Package.owns_data`. A new reader that allocates `data` must set it.
