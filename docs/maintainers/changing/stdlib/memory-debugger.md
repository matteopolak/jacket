# Changing Memory debugger

Notes for changing the code behind [Memory debugger](../../../stdlib/memory-debugger.md).

## Making a change

Bookkeeping is in `stdlib/Basic/memory-debugger.jai`. Notifications come from `allocator-call.jai` beside it. Keep heap identity separate from allocation size.

Tests in `stdlib/Basic/tests/`:

- `zero-size-pool-debugging.jai`: empty strings, resizing an empty range and report totals with a flat-pool allocator.
- `flat-pool-debugging.jai` and `pool-debugging.jai`: reset, release and block tracking.

```sh
JAIC_STDLIB="$PWD/stdlib" jacket test --path stdlib/Basic --exact zero-size-pool-debugging --interp
```

## What it relies on

Basic's context and allocator interface, `Hash_Table` for address indexes, stack-trace metadata, and `Protocol_For_Memory_Visualization` for viewer messages.
