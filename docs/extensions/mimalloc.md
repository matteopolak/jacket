# Mimalloc

`#import "Extensions/Mimalloc"` binds [mimalloc](https://github.com/microsoft/mimalloc) (v2.2.4, MIT) as an `Allocator` for `context.allocator`. It works on macOS and Linux only. On other targets the module is empty.

```jai
#import "Extensions/Mimalloc";

context.allocator = mimalloc_allocator;
numbers := NewArray(1000, int);
array_free(numbers);

heap := make_heap();          // a private heap
text := copy_string("scratch",, heap);
release_heap(heap);           // frees `text` and everything else in it
```

## Allocators and heaps

- `mimalloc_proc` forwards allocate, resize and free to `mi_malloc`, `mi_realloc` and `mi_free`. Blocks are 16-byte aligned. `allocate_aligned` takes any power of two.
- `mimalloc_allocator` uses the calling thread's heap and is safe from every thread. A block can be freed on a different thread from the one that allocated it.
- `make_heap` returns an `Allocator` whose data is a `mi_heap_t`. Allocate from it on the thread that made it. `release_heap` frees every block in one call, so there is no per-block free to forget.
- `IS_THIS_YOURS` answers by address range (`mi_is_in_heap_region`). It is true for any block mimalloc handed out, not only this heap's.
- `usable_size(block)` is at least the size requested. `collect()` returns unused pages to the OS now.
- Running `STARTUP`, `SHUTDOWN` or `THREAD_START` does nothing. `THREAD_STOP` calls `mi_thread_done`.

mimalloc is not faster than the default allocator for single-threaded small blocks. Its advantages are the private heaps and cross-thread frees. `jacket bench --path stdlib/Extensions/Mimalloc` compares it with the default allocator.

## Environment variables and library location

mimalloc reads `MIMALLOC_*` environment variables at startup, for example `MIMALLOC_VERBOSE=1`. The library is built into `target/native-libs/<os>-<arch>/`, and `jaic` finds it there. Release archives ship it.

## Requirements

The native library from [`tools/native/native-libs.json`](../tools/native-libs.md), and `Basic`. Tests are in `stdlib/Extensions/Mimalloc/tests`.

## Changing it

- **Upgrade mimalloc.** Change `revision`, the URL and `sha256` of the `mimalloc` source in `tools/native/native-libs.json`, then run `PYTHONPATH=tools python3 tools/native/build_native_libs.py mimalloc`.
- **New binding.** Add the `#foreign` declaration under `#scope_file` in `module.jai`. C `size_t` is `u64`, and `mi_heap_t*` is `*void`.
- **Windows** is not supported. It would need `bcrypt` and `advapi32` at link time and a `platforms` entry.
