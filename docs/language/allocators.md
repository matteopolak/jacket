# Allocators and temporary storage

Allocators, `new`, `alloc`, heap and temporary storage.

## Allocators

### Form and ownership

An allocator is a single procedure pointer rather than a set of separate function pointers. The allocator procedure carries a data pointer internally. Types do not own allocators; the caller decides which allocator applies. [@jblow-clips-2026-09-10-jonathan-blow-solving-dependency-hell-memory, 0:13:33] [@jblow-2023-01-29-programming-language-q-january-2023, 0:29:45] [@jblow-stream-2021-12-10-sub-only-night-time-undo-ui, 0:52:00] [@jblow-2019-08-13-refactoring-portions-code-generator, 1:07:01]

### Checks

The compiler checks that memory is freed with the allocator that allocated it. That check ignores the procedures `temporary_allocator_proc` and `pool_allocator_proc`. [@jblow-stream-2023-09-03-short-compiler-stream, 0:07:25] [@jblow-stream-2023-09-03-short-compiler-stream, 0:16:06]

### Initialization and calls

Allocation of memory and its initialization are distinct steps in Jai. Jai lacks automatic memory management that allocates implicitly. The compiler does not currently provide `allocate`. Calls to an allocator are illegal from the moment it is shut down until it is started again. [@jblow-stream-2019-09-04-compiler-progress-report, 1:12:31] [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 1:17:52] [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 1:17:59] [@tsoding-daily-2025-01-18-jai-situation-insane, 1:15:54]

### Heap and pool allocators

Pre-allocated heap memory is tied to whichever allocator is in effect when the pre-allocation occurs. Clearing a heap is a supported operation once its memory is no longer required. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:32:01] [@jblow-stream-2021-03-21-lets-documenting-about-memory-management, 2:04:00]

The pool allocator takes blocks from a slower allocator and hands them out quickly. Resetting a pool allocator releases all memory that was allocated from it. The temporary allocator may be made the main allocator of a program. A pooled allocator can likewise be the heap's main allocator. [@jblow-2015-05-21-demo-implicit-context, 0:04:44] [@tsoding-daily-2026-07-10-making-adaptable-music-player, 1:04:18] [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 3:25:57] [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 3:26:05]

## Temporary storage

### Definition

Temporary storage is a region of memory for short-lived values, such as intermediate calculations. It behaves as an arena allocator with a set capacity, and its memory is not taken from the stack. Temporary storage is held within the context, which makes it reachable by all code, including the standard library. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 1:34:09] [@jblow-clips-2026-10-12-jais-alternative-garbage-collection, 0:02:29] [@jblow-stream-2019-01-29-game-engine-programming, 0:50:40] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 2:44:26] [@jblow-2017-06-05-demo-temporary-storage-expandable-context, 0:02:43]

The default temporary storage is reached through a pointer that the context stores. The number of temporary storages a program can create is not limited. Both the temporary allocator and its supporting machinery are implemented in user space. [@jblow-2022-12-21-programming-language-q-december-2022, 1:36:08] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:42:58] [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:43:01]

### Allocation and lifetime

A request for n bytes moves the storage's pointer forward by n and yields the block that was reserved. The temporary allocator is linear, so it advances a position as space remains. Temporary storage is a separate arena backed by overflow pages, and its allocations may be freed at intervals without a reset. [@jblow-clips-2026-10-12-jais-alternative-garbage-collection, 0:02:37] [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:37:40] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 2:50:42]

Temporary storage releases nothing by itself; the choice of when memory is freed belongs to the program. Dynamic arrays allocated from the temporary allocator need no explicit deallocation. [@jblow-stream-2019-01-29-compiler-programming-game-code-cleanup-no, 0:50:15] [@jblow-stream-2019-01-29-compiler-demo, 1:07:58]

A procedure may hand back a block drawn from temporary storage. Memory obtained with `alloc A` in a procedure's local stack frame is not valid as a return value. Temporary storage can be used at any time. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:35:10] [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 1:18:19] [@jblow-2017-06-05-q-temporary-storage-expandable-context, 0:14:51] [@jblow-stream-2022-02-24-compilermas, 0:14:37]

Temporary storage is not suitable for data meant to persist beyond the frame it was created in, or to be visible to other threads. Passing a pointer into temporary storage to another thread is discouraged. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:30:21] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:29:47]

### Reset

Temporary storage has no awareness of the main loop's end, so the program must call the reset itself. The caller decides when a reset happens, and contents persist across frames unless a reset occurs. [@jblow-stream-2021-03-21-lets-documenting-about-memory-management, 2:35:54] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:33:38] [@jblow-2017-06-05-demo-temporary-storage-expandable-context, 0:07:03]

A procedure that allocates from temporary storage and pairs `get mark` with `defer` and `reset` gets the behaviour of a secondary stack. A reset performed wrongly may cause a defect. [@jblow-2017-06-05-q-temporary-storage-expandable-context, 0:01:51] [@jblow-clips-2026-10-12-jais-alternative-garbage-collection, 0:02:48] [@jblow-2017-06-05-q-temporary-storage-expandable-context, 0:14:35]

### Threads

Each thread has its own temporary storage. Storage reached through the context is bound to its thread, so only the running thread ought to change it. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:28:11] [@jblow-stream-2020-12-04-debug-then-maybe-lets-documenting-then, 1:24:05]

Each thread's temporary storage begins as a value copy of the starting storage, so changes to a thread's storage do not alter the fields of the starting storage. Initializing temporary storage for a thread is intended to configure that thread's storage. On a thread, the storage can be given a different allocator, and cleanup then releases only the data and overflow pages owned by the allocator that was used for that storage. [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 1:24:47] [@jblow-stream-2020-12-04-debug-then-maybe-lets-documenting-then, 1:37:00] [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 0:47:20]

### Overflow and fallback

Exhaustion of temporary storage hands the request to its overflow allocator. By default, a further page is allocated and chained onto a linked list once the current one is used up, and the behaviour on exhaustion is configurable. The default allocator, the general heap, serves temporary allocation when a new context lacks its own temporary storage. [@the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real, 1:31:25] [@valigo-2025-11-13-opengl-bindings-from-scratch-jai, 1:10:55] [@valigo-2025-11-13-opengl-bindings-from-scratch-jai, 1:11:07] [@valigo-2025-11-13-opengl-bindings-from-scratch-jai, 1:11:38]

## Compile-time allocation

Compile-time allocations are released when the compiler exits and are never carried into the program's runtime. The compiler guarantees that individual allocations made during compile-time execution are stored packed together. Code run during compilation may invoke procedures that draw on temporary storage. [@valigo-2026-05-19-world-not-ready-jai, 0:39:21] [@jblow-stream-2021-03-24-late-night-tired-but-making-gains, 0:16:56] [@jblow-stream-2019-01-29-game-engine-programming, 1:12:02]
