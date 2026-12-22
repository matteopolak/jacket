# The context

The implicit `context`, `push_context` and `#add_context`.

## The implicit context

The context is passed to every procedure as a hidden argument, and it is the first parameter in the parameter list. A caller does not name the context when it calls a procedure. A procedure reached through a C call routine requires a context before it can execute.[1][2][3][4][5]

Callers pass the context by reference, so its data is not copied at each call, and a change a callee makes to the context can be seen by the caller. A context may be stored at any location, and the code using it holds only a pointer.[6][7]

A procedure changes the context by writing to one of its members or by pushing a new context. A member change is visible to procedures called afterward and persists after the procedure returns. A callee may place information in the context for its caller to read.[8][9][10][11]

## Representation

The context itself is a structure held in memory, and code handles it through a pointer. The compiler stores that pointer outside thread-local storage and does not reserve R15 to hold it. Which register carries the context pointer is implementation-defined and differs by architecture.[12][13][14][15][16]

## Context members

The context begins with the members of `Context_Base`, and procedures may append further members to it. A custom context starts with the base context fields at its beginning. The compiler implements `context` itself, and the standard library does not. The base struct is available throughout the whole program.[17][18][19][20]

The base context holds a stack trace, a thread identifier, the allocation procedures, the logging and assertion procedures, and temporary storage. Some of these fields determine how allocation and logging behave. `Context_Base` holds a pointer to `Temporary_Storage`, and that pointer can be redirected to another storage object of the same kind.[21][22][23][24]

Every function that accepts a context knows the context type at compile time. Two pushed contexts can hold different values in their fields while sharing one type and one set of fields.[25][26]

## Adding members with `#add_context`

The directive takes a declaration, and that declaration enters the context unchanged. Arbitrary statements may also follow it. The following adds a member named `epic_fail` of type `Test_Report` to the context.[27][28][29]

```jai
#add_context epic_fail: Test_Report;
```

A declaration that carries an initial value makes the member hold that value from the start. The following adds a member `value` initialized to 42.[30]

```jai
#add_context value := 42;
```

Declarations from `#add_context` are processed before any function is compiled. Once the compiler has settled what the context contains, the context is locked and no member can be inserted into it. If the context does not compile, the program cannot proceed.[31][32]

The main program and every module it uses may add members to the context. The compiler adds the base context as its first `add context` operation.[33][34]

The members `#add_context` adds follow the base ones in alphabetical order of their names, so the layout of `Context` depends only on which members exist, not on the order modules are imported or loaded. A host program and a dynamic library built in a separate compile that add the same members agree on every offset, and can pass `context` across the boundary. A member declared after compile-time code has already used the context goes after the others, so the offsets of the earlier members hold; in that case the layout also depends on when the member loaded.

## Initialization

Code that the compiler runs when the program begins sets the context up. Setup of a context happens before the context is first used, and teardown happens after that use ends. Temporary storage for a new context is set up before `push_context` is called.[35][36][37]

## The `context` keyword

`context` is a keyword that denotes the global data record and cannot be used as an ordinary identifier. The compiler rejects a struct literal that assigns a value to `context`. At global scope the keyword has no meaning.[38][39]

Using `context` in a construct that has no context is a compile error. Taking the address of something reached through `context` is an error in a scope where that operation is meaningless, such as global scope.[40][41]

## Pushing a context

`push_context` makes the given context current. A context passed to it is taken by value, so what the block changes is not written back; a pointer to a context is used as it is. The pushed context is in effect inside the braces that follow, and when that scope closes, the prior context becomes current again.[42][43][44]

A `#context` scope makes the selected context the global context while the scope lasts, and it applies on that thread. A custom context may hold members that are set before it is pushed. Code in the pushed scope can read such a member through the context rather than through a global variable. The following sets `current_level_set` on `new_context` and then pushes it.[45][46]

```jai
new_context.current_level_set = editor_level_set
push_context new_context
```

Copying the context, modifying the copy and then pushing the copy leaves subsequent code unaffected. A procedure may push a new context, and that context is popped automatically.[47][48]

`push_context` is written with a block, `push_context ctx { ... }`, or as `push_context,defer_pop ctx;`, which keeps the context until the end of the enclosing block. A bare `push_context ctx;` is a compile error.[49]

## Allocators

Procedures use `context.allocator` as their default allocator, and that allocator may be overridden while the program runs. The standard memory allocator obtains memory by calling `context.allocator`, and programs may request memory from `context.allocator` directly.[50][51][52]

The compiler accepts `context.allocator` as the default value of a function argument, as a special case. Arrays whose size is dynamic draw their memory from `context.allocator`, and so do string allocations. The allocator field of the context determines which allocator external libraries employ for dynamic memory.[53][54][55][56][57]

If no allocator is named explicitly, allocation uses the contextual allocator when one is set, and otherwise the system's default allocator is used. A thread that receives a logging context while its allocator is null allocates through the system allocator.[58][59]

An allocator placed in the context reaches every procedure called beneath it, library code included. The allocator can be replaced by exchanging `context.allocator` for another. A context change can temporarily substitute an allocator or logger for a portion of the program.[60][61][62][63]

Within the scope of a pushed context, default allocation uses the allocator held by that context. Custom procedures may be substituted for the procedure pointers held in the context, so code that never anticipated allocator substitution still receives the substituted allocator. Custom allocators may be placed into the context, and the temporary allocator may be changed. Wrapping a library call in a context that uses the temporary allocator sends its allocations to temporary storage.[64][65][66][67]

## Threads

Each thread owns a separate context, and a context is not designed to be shared between threads. A thread receives its context as a pointer. Reading context data is thread-safe.[68][69][70][71][72]

The context behaves as thread-local without using operating-system thread-local storage. The temporary allocator keeps its per-thread data in the context instead.[73][74]

[1]: @valentin-ignatev-2026-04-16-ai-jai-future-programming 0:23:00
[2]: @reddit-2025-10-16-do-you-know-how-implicit-context-njtvsry
[3]: @jblow-stream-2020-07-23-compiler-lets-documenting 0:21:54
[4]: @gabriel-miranda-2026-11-02-making-ui-library-from-scratch-using 0:41:53
[5]: @gabriel-miranda-2026-11-02-making-ui-library-from-scratch-using 0:36:49
[6]: @jblow-2015-05-21-q-implicit-context 0:01:58
[7]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 1:20:09
[8]: @jblow-stream-2020-07-23-compiler-lets-documenting 0:27:14
[9]: @jblow-stream-2020-07-23-compiler-lets-documenting 0:42:36
[10]: @gabriel-miranda-2026-11-02-making-ui-library-from-scratch-using 0:37:21
[11]: @jblow-stream-2019-01-29-libraries-discussion 0:08:50
[12]: @reddit-2025-10-16-do-you-know-how-implicit-context-njruci1
[13]: @jblow-stream-2023-06-28-programming-language-user-q 1:51:22
[14]: @jblow-stream-2019-01-29-compiler-programming-2 1:54:51
[15]: @jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup 1:52:30
[16]: @jblow-stream-2019-01-29-compiler-programming-more-polymorphism-cleanup 1:51:46
[17]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 0:44:30
[18]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:41:52
[19]: @jblow-stream-2020-07-23-compiler-lets-documenting 0:25:57
[20]: @jblow-2017-06-05-demo-temporary-storage-expandable-context 0:01:35
[21]: @jblow-stream-2020-07-23-compiler-lets-documenting 0:24:50
[22]: @nuno-afonso-2020-01-29-joy-programming-jai-part-10-contexts 0:00:32
[23]: @jblow-stream-2020-07-23-compiler-lets-documenting 0:38:03
[24]: @reddit-2023-02-10-transcript-december-2022-qa-j7ycipk
[25]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:39:43
[26]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:41:17
[27]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 0:45:34
[28]: @jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks 2:29:16
[29]: @valigo-2025-11-05-systems-programming-linux-jai-test-runner 1:01:31
[30]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 2:27:25
[31]: @jblow-stream-2022-01-14-dangerous-threads-crew-starring-casey-white 0:59:26
[32]: @jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff 1:50:04
[33]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 0:46:10
[34]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:43:50
[35]: @jblow-stream-2019-01-29-compiler-work 3:56:26
[36]: @tsoding-daily-2021-02-19-simulating-computer-cellular-automata-day-4 0:25:50
[37]: @the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real 2:01:13
[38]: @jblow-stream-2026-02-05-value 0:43:30
[39]: @jblow-stream-2025-07-24-maybe-few-chill-compiler-things-i 0:25:02
[40]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 4:23:21
[41]: @jblow-stream-2025-07-24-maybe-few-chill-compiler-things-i 0:53:45
[42]: @jblow-stream-2023-06-28-programming-language-user-q 1:51:30
[43]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 1:18:43
[44]: @tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai 1:46:45
[45]: @jblow-2017-11-27-game-engine-programming-turn-based-game 1:42:36
[46]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:50:02
[47]: @context-free-2022-08-01-context-dynamic-scope-lisp-jai-odin 0:10:43
[48]: @context-free-2022-08-01-context-dynamic-scope-lisp-jai-odin 0:10:32
[49]: @jblow-stream-2025-02-23-christmas-compiler-cleanup-club 3:49:00
[50]: @jblow-stream-2021-03-21-lets-documenting-about-memory-management 3:07:01
[51]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 0:21:19
[52]: @jblow-stream-2020-07-23-compiler-lets-documenting-2 0:22:57
[53]: @jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice 0:47:34
[54]: @jblow-2023-03-14-compiler-q-march-4-2023 0:47:34
[55]: @nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language 0:41:28
[56]: @valigo-2025-10-27-native-desktop-programming-immediate-mode-ui 0:56:04
[57]: @the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real 0:18:30
[58]: @jblow-2015-05-21-demo-implicit-context 0:45:10
[59]: @jblow-2015-05-21-q-implicit-context 0:04:51
[60]: @janpaul123-2021-02-10-jp-plays-jai-twitch-stream-2020 1:27:55
[61]: @jblow-2015-05-21-demo-implicit-context 0:18:16
[62]: @lambdaconf-2025-07-09-jonathan-blow-jai-demo-design-explanation 1:06:55
[63]: @jblow-stream-2025-03-17-documentholio 2:52:51
[64]: @the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real 1:05:32
[65]: @jblow-2017-06-05-demo-temporary-storage-expandable-context 0:01:56
[66]: @jblow-2020-12-06-q-programming-language-users 2:48:09
[67]: @jblow-2017-06-05-q-temporary-storage-expandable-context 0:26:55
[68]: @jblow-stream-2020-07-23-compiler-lets-documenting 0:22:04
[69]: @raphael-luba-2025-07-30-smashing-bugs-compiler 0:12:05
[70]: @valigo-2025-10-19-test-runner-from-scratch-advanced 1:40:54
[71]: @jblow-stream-2023-03-30-highlight-programming-language-q 0:27:17
[72]: @jblow-clips-2026-11-27-jonathan-blow-how-closures-should-work 0:09:49
[73]: @valigo-2025-10-19-test-runner-from-scratch-advanced 2:10:07
[74]: @valigo-2025-11-13-opengl-bindings-from-scratch-jai 1:11:22
