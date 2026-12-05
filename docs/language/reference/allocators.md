# Allocators and temporary storage

Allocators, `new`, `alloc`, heap and temporary storage.

## Allocators

### Allocator procedures

An allocator is not meant to belong to a type. [@jblow-stream-2021-12-10-sub-only-night-time-undo-ui, 0:52:00] An allocator proc holds a data pointer internally. [@jblow-2023-01-29-programming-language-q-january-2023, 0:29:45]

### Allocator lifetime

The first startup of an allocator yields data that describes the first heap. [@tsoding-daily-2025-01-18-jai-situation-insane, 1:15:28] Calls to an allocator are illegal from the moment it shuts down until it starts again. [@tsoding-daily-2025-01-18-jai-situation-insane, 1:15:54]

### Pool allocators

A pool allocator takes blocks from a slower allocator and hands out their parts quickly. [@jblow-2015-05-21-demo-implicit-context, 0:04:44] A reset of a pool empties it completely, releasing every allocation made inside. [@tsoding-daily-2026-07-10-making-adaptable-music-player, 1:04:18]

### Heap

The default allocator is the general heap allocator. [@valigo-2025-11-13-opengl-bindings-from-scratch-jai, 1:11:38] A heap can be cleared once it is no longer required. [@jblow-stream-2021-03-21-lets-documenting-about-memory-management, 2:04:00] Jai does not perform implicit allocation through automatic memory management. [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 1:17:52] Allocation and initialization are distinct steps in Jai. [@jblow-stream-2019-09-04-compiler-progress-report, 1:12:31] A pooled allocator or the temporary allocator can serve as the main allocator of a program. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 3:26:05] [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 3:25:57] On WASM, creating several heaps and then destroying them is not supported at present. [@raphael-luba-2023-11-17-jai-compiler-figuring-out-wasm-situation, 1:08:41]

### Allocator selection

The caller chooses which allocator is used, so string allocation behaviour depends on that choice. [@jblow-2019-08-13-refactoring-portions-code-generator, 1:07:01] A hash table allocates with its explicitly set allocator when one is present, and with the allocator from the caller's context otherwise. [@jblow-2016-05-07-demo-first-class-ish-types, 0:15:01] Heap memory that is pre-allocated is served by the allocator that happens to be active when the pre-allocation occurs. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:32:01] Passing null as an allocator parameter replaces that parameter's default, and no check restores the default. [@jblow-stream-2021-03-21-lets-program-video-game-also-snacks, 1:01:30]

### Allocator scope

`push_allocator` routes heap allocations through a given allocator, and the routing ends when the enclosing scope does. [@tsoding-daily-2026-07-10-making-adaptable-music-player, 1:01:14] A pushed allocator is not guaranteed to be used by allocations made inside external functions. [@tsoding-daily-2026-07-10-making-adaptable-music-player, 1:05:52]

### Allocator checks and errors

The compiler checks memory freed with an allocator other than the one that allocated it, and the memory report names both allocators. [@jblow-stream-2023-09-03-short-compiler-stream, 0:07:25] [@jblow-stream-2023-09-03-short-compiler-stream, 0:37:36] That check ignores allocations made through `temporary_allocator_proc` and `pool_allocator_proc`. [@jblow-stream-2023-09-03-short-compiler-stream, 0:16:06] The leak detector uses hooks in allocators to record each allocation and free, and flags allocations that were never freed as possible leaks. [@jblow-stream-2023-09-13-compiler-gun-ice-cream-cleaning, 0:24:20] Calling `set_allocators` while shader parsing is in progress makes the compiler print an error. [@jblow-stream-2021-11-21-cutting-down-trees, 0:59:18]

## Compile-time allocation

Data allocated at compile time lives for the entire compilation. [@jblow-stream-2021-06-29-delivering-value-people, 1:14:07] Compile-time allocations are released when the compiler terminates and never reach runtime. [@valigo-2026-05-19-world-not-ready-jai, 0:39:21] Allocations made during compile-time execution are guaranteed to sit side by side. [@jblow-stream-2021-03-24-late-night-tired-but-making-gains, 0:16:56]

## Temporary storage

### Structure

Temporary storage is regional memory meant for short-lived data, such as intermediate results. [@compiler-options-memory-2026-11-19-learning-jai-programming-episode-2, 1:34:09] Temporary storage works as an arena allocator over a buffer whose size is fixed. [@jblow-clips-2026-10-12-jais-alternative-garbage-collection, 0:02:29] Requesting n bytes moves the storage pointer forward by n bytes and yields the reserved block. [@jblow-clips-2026-10-12-jais-alternative-garbage-collection, 0:02:37] The temporary allocator and its storage machinery are implemented entirely in user space. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:43:01] A program may create an arbitrary number of temporary storages. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:42:58]

### Context

Temporary storage is kept in the context, each thread has its own copy, and the default temporary storage is referenced by a pointer held in the context. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 2:44:26] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:28:11] [@jblow-2022-12-21-programming-language-q-december-2022, 1:36:08] Since the storage sits in the context, every caller reaches it, library code and third-party packages included. [@jblow-2017-06-05-demo-temporary-storage-expandable-context, 0:02:43]

### Use

Many allocations in Jai go through the temporary allocator. [@x-2025-07-10-1943440963378254012] Temporary storage may be used at any point. [@jblow-stream-2022-02-24-compilermas, 0:14:37] Using the temporary allocator to build an array in user-level code is legal. [@jblow-stream-2022-07-31-value-go-brrrrrrr, 1:06:56]

### Allocation behaviour

Allocation in temporary storage is linear: the pointer moves forward whenever room remains. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 2:50:42] Single items allocated from temporary storage cannot be released separately. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 2:53:06] A dynamic array that uses the temporary storage allocator needs no explicit free. [@jblow-stream-2019-01-29-compiler-demo, 1:07:58] [@jblow-2018-02-13-demo-arguments-after-varargs-array-bool, 0:57:02] Temporary storage allocations can be returned from a procedure, whereas memory on the stack is gone once the procedure returns. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:35:10] [@jblow-stream-2021-11-13-late-night-compiler-fixprovements, 1:18:19] The storage is never placed on the call stack. [@jblow-stream-2019-01-29-game-engine-programming, 0:50:40] Routines that use temporary storage can be called from a compile-time metaprogram. [@jblow-stream-2019-01-29-game-engine-programming, 1:12:02]

### Lifetime and reset

Unless it is reset, temporary storage keeps what it held at the end of a frame when the next frame begins. [@jblow-2017-06-05-demo-temporary-storage-expandable-context, 0:07:03] Programs that run frame by frame may empty temporary storage once every frame. [@jblow-clips-2026-10-12-jais-alternative-garbage-collection, 0:02:48] Using temporary storage requires resetting it correctly, or it can cause a bug. [@jblow-2017-06-05-q-temporary-storage-expandable-context, 0:01:51] Temporary storage cannot detect when the main loop ends, so the caller decides when temporary storage is reset. [@jblow-stream-2021-03-21-lets-documenting-about-memory-management, 2:35:54] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:33:38]

### Threads

Each thread's temporary storage starts as a value copy of the starting storage, so changes to the thread's storage leave the starting storage's fields unchanged. [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 1:24:47] A thread can install another allocator as its temporary storage. [@jblow-stream-2021-05-15-bugsnax-from-mailbag, 0:47:20] Context-based temporary storage is per-thread: setting it up for a thread assigns storage to that thread, and modifications should come only from the thread that is running. [@jblow-stream-2020-12-04-debug-then-maybe-lets-documenting-then, 1:24:05] [@jblow-stream-2020-12-04-debug-then-maybe-lets-documenting-then, 1:37:00] Pointers that refer to temporary storage must not be handed to another thread. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:29:47] Temporary storage does not suit data that has to outlive the current frame, nor data that other threads must read. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:30:21]

### Overflow and fallback

Once temporary storage has no room left, its overflow allocator supplies memory. [@the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real, 1:31:25] When the current page is used up, Jai allocates another page and links it into a linked list by default, and the response to a full page can be configured. [@valigo-2025-11-13-opengl-bindings-from-scratch-jai, 1:10:55] [@valigo-2025-11-13-opengl-bindings-from-scratch-jai, 1:11:07] Temporary storage uses its own arena, extended by overflow pages, and allocations in it can be freed periodically without a reset. [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:37:40] The temporary allocator falls back to the default allocator when a context is created without its own temporary storage, and uninitialized temporary storage uses the default allocator implicitly. [@valigo-2025-11-13-opengl-bindings-from-scratch-jai, 1:11:38] [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 2:58:31] Calling `temporary_allocator_proc` directly bypasses any replacement temporary storage that the caller supplied. [@reddit-2023-02-10-transcript-december-2022-qa-j7ycipk]

## Stack size

A large array placed on the stack may crash a release build, because the release stack is smaller than the debug stack. [@onelivesleft-2021-12-05-advent-code-2021-day-5-jai, 1:30:48]
