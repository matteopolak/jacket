# Changing Default allocator

Notes for changing the code behind [Default allocator](../../../stdlib/default-allocator.md).

## Making a change

## Making a change

- `tagged` writes the tag and records the size. It runs after every `ALLOCATE` and `RESIZE`, because a resize can move the contents (`regrow_contents` does not move the prefix with them). Anything new that hands out or moves a block must call it.
- `untag` runs before the block is released, which is what makes a second free of it fail.
- The prefix is 32 bytes (`PREFIX`) to keep `malloc` alignment. The region word is last, the tag is before it, and the size is before that.

## Tests

`stdlib/Default_Allocator/tests/stack-addresses.jai` frees and resizes locals, frees a block twice, and frees blocks on other threads. It runs natively and under `--interp`, on every target.

## What it relies on

`internal/libc` for `malloc`, `realloc` and `free`, and `Basic` for `assert`.
