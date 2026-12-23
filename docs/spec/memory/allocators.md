# Allocators and temporary storage

Allocators, `New`, `alloc`, heap and temporary storage.

## Allocator model

Jai never allocates implicitly and has no automatic memory management. Allocation and initialization are separate operations. An allocator takes the form of one procedure pointer, not a bundle of individual function pointers. Types are not intended to own allocators.[1][2][3][4][5]

Allocators come in several kinds, and the caller picks the allocator, so the allocation behaviour of a string varies with that choice.[6][7]

## Allocator lifetime

An allocator may be shut down and started again. Calls to it are not allowed while it is shut down.[8][9]

## Freeing

Freeing memory through an allocator other than the one that allocated it is a bug. The default allocator checks at run time for a pointer it did not allocate, and stops the program. The memory debugger reports such a mismatch too, except for memory of the temporary allocator and of a pool.[10][11]

## Heaps and pools

A heap can be released as a whole once it is no longer required. Heap memory allocated ahead of time is handled by the allocator that is in effect at that moment. A program may use the temporary allocator as its main allocator, which is not the usual arrangement, and a pooled allocator may serve as the heap's main allocator.[12][13][14][15]

A pool allocator draws blocks from a slower allocator and then portions them out rapidly. Releasing every allocation in a pool returns the pool to its initial state. Resetting a pool allocator releases everything allocated within it.[16][17][18]

## Temporary storage

### Structure

Temporary storage is a regional memory area for data with brief lifetimes, such as intermediate results. The context refers to the default temporary storage through a pointer. Its core is a fixed-size buffer that serves as an arena, with overflow pages for what does not fit. A program may create temporary storages in any quantity.[19][20][21][22][23][24]

Temporary storage lies outside the stack. Requesting n bytes moves the cursor n bytes forward and returns the block that begins at the earlier position. The temporary allocator uses a linear strategy, advancing its pointer while free memory is available.[25][26][27]

Being part of the context makes temporary storage available to the standard library and to third-party code. The temporary allocator and its infrastructure are implemented entirely in user space. Temporary storage may be used at any point.[28][29][30]

### Lifetime and reset

Unlike stack-frame memory, which ends when its procedure returns, a temporary storage allocation may be returned from the procedure that made it. Temporary storage is also unsuitable for data that must outlive the current frame or be observed by another thread.[31][32][33]

Temporary storage keeps its state from one frame to the next unless it is reset, and resetting it wrongly can introduce a bug. The caller must reset it, because temporary storage cannot detect the end of the main loop. Using a saved mark and a deferred reset with temporary storage inside a procedure gives that procedure the effect of a secondary stack.[34][35][36][37][38]

The temporary allocator does not free memory on its own; the program decides when memory is released. A dynamic array that uses the temporary allocator needs no explicit free.[33][39]

### Overflow and fallback

Once temporary storage is exhausted, allocation falls to its overflow allocator. The behavior when a temporary allocator page fills up can be configured, and by default another page is obtained and linked into a list. A context that is created without its own temporary storage makes the temporary allocator fall back to the default allocator, which is the general heap allocator.[40][41][42][43]

### Threads

A thread's temporary storage starts out as a copy of the storage it began from, so modifying it leaves the original storage's fields untouched. Each thread keeps its own temporary storage, and the thread that is executing is the only one that should alter it. Pointers into temporary storage should not be passed to another thread. A thread may replace the allocator of its temporary storage, and cleanup then releases only the initial data and overflow pages owned by the earlier allocator.[44][45][46][47][48]

## Compile-time allocation

Allocations made during compilation last for the whole compilation and are released when the compiler exits. The running program cannot use that memory; a value that a `#run` hands to the program is copied into it. Compile-time metaprograms are permitted to invoke procedures that draw on temporary storage.[49][50][51]

[1]: @jblow-stream-2021-11-13-late-night-compiler-fixprovements 1:17:52
[2]: @jblow-stream-2019-09-04-compiler-progress-report 1:12:31
[3]: @jblow-2019-07-27-q-compiler-progress-report-july-2019 0:21:06
[4]: @jblow-clips-2026-09-10-jonathan-blow-solving-dependency-hell-memory 0:13:33
[5]: @jblow-stream-2021-12-10-sub-only-night-time-undo-ui 0:52:00
[6]: @jblow-stream-2019-09-04-game-pro-gramming 1:52:02
[7]: @jblow-2019-08-13-refactoring-portions-code-generator 1:07:01
[8]: @tsoding-daily-2025-01-18-jai-situation-insane 1:15:28
[9]: @tsoding-daily-2025-01-18-jai-situation-insane 1:15:54
[10]: @jblow-stream-2023-09-03-short-compiler-stream 0:07:25
[11]: @jblow-stream-2023-09-03-short-compiler-stream 0:16:06
[12]: @jblow-stream-2021-03-21-lets-documenting-about-memory-management 2:04:00
[13]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 0:32:01
[14]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 3:25:57
[15]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 3:26:05
[16]: @jblow-2015-05-21-demo-implicit-context 0:04:44
[17]: @jblow-2015-05-21-demo-implicit-context 0:08:36
[18]: @tsoding-daily-2026-07-10-making-adaptable-music-player 1:04:18
[19]: @compiler-options-memory-2026-11-19-learning-jai-programming-episode-2 1:34:09
[20]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 2:44:26
[21]: @jblow-2022-12-21-programming-language-q-december-2022 1:36:08
[22]: @jblow-clips-2026-10-12-jais-alternative-garbage-collection 0:02:29
[23]: @valigo-2025-10-27-native-desktop-programming-immediate-mode-ui 0:37:40
[24]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:42:58
[25]: @jblow-stream-2019-01-29-game-engine-programming 0:50:40
[26]: @jblow-clips-2026-10-12-jais-alternative-garbage-collection 0:02:37
[27]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 2:50:42
[28]: @jblow-2017-06-05-demo-temporary-storage-expandable-context 0:02:43
[29]: @valigo-2025-11-23-opengl-work-will-continue-until-morale 0:43:01
[30]: @jblow-stream-2022-02-24-compilermas 0:14:37
[31]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 3:35:10
[32]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 3:30:21
[33]: @jblow-stream-2019-01-29-compiler-programming-game-code-cleanup-no 0:50:15
[34]: @jblow-stream-2021-03-21-lets-documenting-about-memory-management 2:35:54
[35]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 3:33:38
[36]: @jblow-2017-06-05-demo-temporary-storage-expandable-context 0:07:03
[37]: @jblow-2017-06-05-q-temporary-storage-expandable-context 0:01:51
[38]: @jblow-2017-06-05-q-temporary-storage-expandable-context 0:14:35
[39]: @jblow-stream-2019-01-29-compiler-demo 1:07:58
[40]: @the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real 1:31:25
[41]: @valigo-2025-11-13-opengl-bindings-from-scratch-jai 1:10:55
[42]: @valigo-2025-11-13-opengl-bindings-from-scratch-jai 1:11:07
[43]: @valigo-2025-11-13-opengl-bindings-from-scratch-jai 1:11:38
[44]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 1:24:47
[45]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 3:28:11
[46]: @jblow-stream-2020-12-04-debug-then-maybe-lets-documenting-then 1:24:05
[47]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 3:29:47
[48]: @jblow-stream-2021-05-15-bugsnax-from-mailbag 0:47:20
[49]: @jblow-stream-delivering-value-people 1:14:07
[50]: @valigo-2026-05-19-world-not-ready-jai 0:39:21
[51]: @jblow-stream-2021-03-24-late-night-tired-but-making-gains 0:16:56
