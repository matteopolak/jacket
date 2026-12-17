# Default allocator

`Default_Allocator` is the allocator behind `context.allocator`. Two backends share one module:

- A heap allocator on x64 (except iOS).
- A thin wrapper over the C library's `malloc` everywhere else: arm64 macOS and Linux, wasm and iOS.

## Invalid pointer checks

Both backends refuse to free or resize a pointer they did not hand out.

- **x64.** Every live block is in a table keyed by address (`default-heaps.jai`). A free or resize of a pointer the table does not hold is reported.
- **Everywhere else** (`default-c.jai`). Each block starts with a 32-byte prefix holding three words:
  - the size the block was last allocated or resized to,
  - a tag (the address of the contents mixed with a constant),
  - the region word that `aligned-blocks.jai` needs for `free`.

  A free or resize checks the tag first, then that its `old_size` is not larger than the recorded size. A local, a global, memory from another allocator or a block that was already freed has no tag. A claim larger than the block fails the size check. In both cases the call is refused with `Default_Allocator received an invalid pointer or source extent` and returns null. Nothing reaches `free`.

The report is an `assert`, so the module parameter `ENABLE_ASSERTS = false` turns it off. The pointer is still left alone.

The check catches any non-owned pointer, not only stack addresses. It costs one load and compare per call. It reads the words just before the pointer, which share a cache line with the region word the allocator already read.

## Module parameters

- `ENABLE_ASSERTS` (default `true`): report invalid pointers with `assert`.
- `ENABLE_VALIDATE_ARGS` (default `true`): check sizes on the x64 backend.
