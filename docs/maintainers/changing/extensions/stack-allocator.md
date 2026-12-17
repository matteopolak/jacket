# Changing Stack_Allocator

Notes for changing the code behind [Stack_Allocator](../../../extensions/stack-allocator.md).

- Each block has a 24-byte header (`Header`) just before its payload: previous cursor, previous newest block, size. Keep `HEADER_SIZE` equal to the struct size, a multiple of 8.
- To make out-of-order release an error, assert in `release` where it sets `RELEASED`.
