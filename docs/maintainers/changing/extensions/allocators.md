# Changing Allocators

Notes for changing the code behind [Allocators](../../../extensions/allocators.md).

- Alignment and bump logic of the arenas are in `allocate` in `frame-arena.jai`. Keep the overflow-safe comparison (`size > capacity - start`). For a deeper history of three or more frames, generalize `Double_Frame_Arena.arenas` and `current_index`: `previous` and `owns` assume two.
- Each stack block has a 24-byte header (`Header`) just before its payload: previous cursor, previous newest block, size. Keep `HEADER_SIZE` equal to the struct size, a multiple of 8. To make out-of-order free an error, assert in `free` where it sets `RELEASED`.
- Tlsf size classes are `SECOND_LEVEL_LOG2`, `SMALL_LIMIT`, `FIRST_LEVEL_SHIFT` and `FIRST_LEVELS` in `tlsf.jai`. `FIRST_LEVELS` must stay 32 (a `u32` bitmap), and `MAX_BLOCK` follows from it (256 GiB). A block's header layout is `Block`; a free block's payload holds the free-list links, so `MIN_BLOCK` must stay at least 32. Any change should keep `check` passing in `tests/tlsf.jai`, which runs 20,000 random operations.
- To upgrade mimalloc, change `revision`, the URL and `sha256` of the `mimalloc` source in `tools/bindings/sources.json`, then run `PYTHONPATH=tools python3 tools/native_libs/build_native_libs.py mimalloc`. For a new binding, add the `#foreign` declaration under `#scope_file` in `mimalloc.jai` (C `size_t` is `u64`, and `mi_heap_t*` is `*void`). Windows would need `bcrypt` and `advapi32` at link time and a `platforms` entry.
- The module depends on `Basic`, `Atomics` and `Bit_Operations`. `jacket bench --path stdlib/Extensions/Allocators` runs the benchmarks of all four.
- The tests of the four allocators share one program, so their helper names carry a prefix (`frame_`, `stack_`, `tlsf_`, `mimalloc_`).
