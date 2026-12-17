# Changing Mimalloc

Notes for changing the code behind [Mimalloc](../../../extensions/mimalloc.md).

- **Upgrade mimalloc.** Change `revision`, the URL and `sha256` of the `mimalloc` source in `tools/bindings/sources.json`, then run `PYTHONPATH=tools python3 tools/native/build_native_libs.py mimalloc`.
- **New binding.** Add the `#foreign` declaration under `#scope_file` in `module.jai`. C `size_t` is `u64`, and `mi_heap_t*` is `*void`.
- **Windows** is not supported. It would need `bcrypt` and `advapi32` at link time and a `platforms` entry.
