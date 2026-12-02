# Tlsf

`#import "Extensions/Tlsf"` is a two-level segregated fit allocator in pure Jai. It allocates and frees in constant time over memory you give it, with a 16-byte header per block. Use it when allocation time must not vary, or to carve a fixed region (a static buffer, a file mapping) into freeable blocks. Allocation time is steady rather than lowest; `jacket bench --path stdlib/Extensions/Tlsf` compares it with the default allocator.

```jai
#import "Extensions/Tlsf";

tlsf: Tlsf;
assert(init(*tlsf, 1024 * 1024));          // or init_in_memory(*tlsf, memory, bytes)
defer fini(*tlsf);

context.allocator = as_allocator(*tlsf);
numbers := NewArray(100, int);
array_free(numbers);
```

## Setup

`init(tlsf, bytes, thread_safe, backing)` takes the pool from `backing` (default `context.allocator`). `init_in_memory` takes memory you own. `add_pool` gives a `Tlsf` up to 8 pools. There are no flags or environment variables. The module depends on `Basic`, `Atomics` and `Bit_Operations`.

## Behaviour

- Allocation failure returns null. Exhaustion never asserts.
- A request rounds up to the next size class before the search, so near exhaustion it can fail while a free block up to 1/16 larger than it exists (never below 256 bytes).
- `resize` grows into a free next block and shrinks by returning the tail. Otherwise it allocates, copies and releases. On failure, the old block stays valid.
- `allocate_aligned` over-allocates, splits the leading gap off as a free block, and trims the tail. Free any block, aligned or not, with `release`.
- `check` validates every block and table entry. It is meant for tests. `statistics` walks the pools.

## Threads

A `Tlsf` has no lock by default. Created with `thread_safe = true`, `tlsf_proc` (and so `context.allocator`) takes a spin lock for each call and reports `MULTIPLE_THREADS`.

`allocate`, `release` and `resize` never lock: call them from one thread or hold your own lock. A preempted lock holder stalls the others.

## Allocator design

- Free blocks are filed by size in a table of 32 first-level rows with 16 second-level slots each. The rows are powers of two from 256. Sizes under 256 bytes have an exact slot.
- Two bitmaps find the first non-empty slot at or above a request with two bit scans.
- Every block is `[previous, size|free, payload...]`. `previous` and the size give both physical neighbours, so `release` merges with free neighbours at once.
- A used block of size zero ends each pool, so no bounds checks are needed.

## Credits

The allocator is the two-level segregated fit design of Masmano, Ripoll, Crespo and Real ("TLSF: a New Dynamic Memory Allocator for Real-Time Systems", 2004). See [Third-party material](../third-party.md) for every credit in the repository.

## Changing it

- Size classes: `SECOND_LEVEL_LOG2`, `SMALL_LIMIT`, `FIRST_LEVEL_SHIFT` and `FIRST_LEVELS` in `module.jai`. `FIRST_LEVELS` must stay 32 (a `u32` bitmap). `MAX_BLOCK` follows from it (256 GiB).
- Header layout: `Block`. A free block's payload holds the free-list links, so `MIN_BLOCK` must stay at least 32.
- Any change should keep `check` passing in `tests/tlsf.jai`, which runs 20,000 random operations.
