# The context

The implicit `context`, `push_context` and `#add_context`.

## Definition

The compiler provides the context, and the standard library does not implement it. [@jblow-stream-2020-07-23-compiler-lets-documenting, 0:25:57] The context is a struct that the compiler supplies to each procedure without the caller naming it. [@jblow-stream-2020-07-23-compiler-lets-documenting, 0:21:54]

## The `context` name

`context` is a keyword that names the global context record. [@jblow-stream-2026-02-05-value, 0:43:30] There is no type named `context`, and the name refers to the context value. [@tsoding-daily-2025-01-18-jai-situation-insane, 0:29:24] The context has no meaning at global scope. [@jblow-stream-2025-07-24-maybe-few-chill-compiler-things-i, 0:25:02]

## Passing and representation

The context is passed as the first parameter of a procedure, as a hidden argument that is part of the calling convention. [@reddit-2025-10-16-do-you-know-how-implicit-context-njtvsry] [@valentin-ignatev-2026-04-16-ai-jai-future-programming, 0:23:00] The compiler represents the context as a pointer. [@jblow-stream-2023-06-28-programming-language-user-q, 1:51:22] A context may be stored at any address, and procedures reach it only through that pointer. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 1:20:09]

Because the context is passed by reference, a call does not copy its data, and edits made inside a callee remain in effect after it returns. [@jblow-2015-05-21-q-implicit-context, 0:01:58] [@gabriel-miranda-2026-11-02-making-ui-library-from-scratch-using, 0:37:21] Changes to context values are passed on to the procedures a procedure calls. [@gabriel-miranda-2026-11-02-making-ui-library-from-scratch-using, 0:37:21] A procedure can hand information back up its call stack by recording it in the context. [@jblow-stream-2019-01-29-libraries-discussion, 0:08:50]

## Structure and contents

The members of the context are packed into a single struct rather than kept as separate contexts. [@jblow-2017-06-05-q-temporary-storage-expandable-context, 0:33:10] The context begins with the members of `Context_Base`, and procedures can add members of their own. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:44:30] The context holds a thread ID, the allocation procedures, a logger, an assertion procedure, the stack trace, and temporary storage. [@jblow-stream-2020-07-23-compiler-lets-documenting, 0:38:03] [@jblow-stream-2020-07-23-compiler-lets-documenting, 0:24:50] [@nuno-afonso-2020-01-29-joy-programming-jai-part-10-contexts, 0:00:32] `Context_Base` holds a pointer to `Temporary_Storage`, and that pointer can be replaced with one referring to another instance of that kind. [@reddit-2023-02-10-transcript-december-2022-qa-j7ycipk]

Each procedure that takes a context knows its type at compile time. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:39:43] The fields of the base context occupy the first positions of a custom context. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:41:52] Two pushed contexts can differ in field values while sharing one type and set of fields. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:41:17]

## Adding members

The main program and the modules it uses can add members to the context. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:46:10] `#add_context` declares a member with a name and a type. [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 1:01:31]

```jai
#add_context epic_fail: Test_Report;
```

`#add_context` can also declare a member with an initial value. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 2:27:25]

```jai
#add_context value := 42;
```

`#add_context` accepts arbitrary statements, including assignments and macro invocations. [@jblow-stream-2022-10-21-finishing-documenting-compiler-stuff-starbucks, 2:29:16] Context additions are processed before any function is compiled. [@jblow-stream-2022-01-14-dangerous-threads-crew-starring-casey-white, 0:59:26]

## Initialization

At program start, the compiler runs code that initializes the context. [@jblow-stream-2019-01-29-compiler-work, 3:56:26] A context is set up before its first use and torn down after it. [@tsoding-daily-2021-02-19-simulating-computer-cellular-automata-day-4, 0:25:50] When a new context is created, its temporary storage is set up before `push_context` runs. [@the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real, 2:01:13]

## Pushing a context

`push_context` installs a new context for the current scope, and the earlier context returns when that scope ends at the closing brace. [@tsoding-daily-2026-05-27-i-rewrote-my-entire-project-jai, 1:46:45] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 1:18:43] Replacing the current context with a newly made one is permitted. [@jblow-2015-05-21-q-implicit-context, 0:02:24] Copying the context before a push and changing the copy keeps those changes away from later code. [@context-free-2022-08-01-context-dynamic-scope-lisp-jai-odin, 0:10:43] Procedures change the context by assigning to its members directly or by pushing a new one. [@jblow-stream-2020-07-23-compiler-lets-documenting, 0:27:14] Changing the context can replace a procedure, for example an allocator or a logger, within one part of the program. [@jblow-stream-2025-03-17-documentholio, 2:52:51]

The flags of `push_context` include `is_backticked` and `defer_pop`. [@jblow-stream-2025-07-19-rip-tear-until-it-done-compiler, 0:28:23] A `push_context` written with backticks is accepted only when it carries `defer pop`. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 3:49:00]

Within a `#context` scope, the selected context becomes the global context, and that holds only for the current thread. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:50:02]

## Allocators

Procedures reach the default allocator through `context.allocator`, and a running program can override that allocator. [@jblow-stream-2021-03-21-lets-documenting-about-memory-management, 3:07:01] The standard memory allocator obtains memory by calling `context.allocator`. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:21:19] A program can call `context.allocator` directly to get memory. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:22:57] The allocation operation passes arguments describing the action the allocator should perform. [@gamelab-conference-2018-07-13-gamelab2018-jon-blows-design-decisions-creating, 0:40:57]

Code that names no allocator uses the contextual allocator when one is set, and otherwise the system default. [@jblow-2015-05-21-demo-implicit-context, 0:45:10] Installing an allocator in the context makes it apply to nested calls, library code included. [@janpaul123-2021-02-10-jp-plays-jai-twitch-stream-2020-lydpai40x54, 1:27:55] Allocation calls made within a pushed context use the allocator held by that context. [@the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real, 1:05:32]

Arrays that grow dynamically obtain their storage from `context.allocator`. [@nwcpp-northwest-c-2024-10-22-productive-programming-jai-programming-language, 0:41:28] Strings are allocated from the context's allocator. [@valigo-2025-10-27-native-desktop-programming-immediate-mode-ui, 0:56:04] The compiler accepts `context.allocator` as the default value of a function argument, as a special case. [@jblow-stream-2023-05-13-highlight-compiler-q-plus-chai-ice, 0:47:34]

Custom procedures can take the place of procedure pointers stored in the context, letting code written without allocator substitution in mind use a substitute allocator. [@jblow-2017-06-05-demo-temporary-storage-expandable-context, 0:01:56] Custom allocators may be registered in the context, and the temporary allocator can be a different one. [@jblow-2020-12-06-q-programming-language-users, 2:48:09] Editing the allocator field of the context determines which allocator a third-party library uses for dynamic memory. [@the-audio-programmer-2023-04-17-chowdsp-coding-livestream-9-jai-real, 0:18:30]

## Threads

Every thread owns a separate context, which is thread-local in effect without relying on operating-system thread-local storage. [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 1:00:59] [@valigo-2025-10-19-test-runner-from-scratch-advanced, 2:10:07] A context is not intended for sharing between threads. [@raphael-luba-2025-07-30-smashing-bugs-compiler, 0:12:05] Read access to the context is thread-safe. [@jblow-clips-2026-11-27-jonathan-blow-how-closures-should-work, 0:09:49] A thread receives its context as a pointer. [@valigo-2025-10-19-test-runner-from-scratch-advanced, 1:40:54]

## Errors

A use of `context` where no context exists is reported as an error. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 4:23:21] Assigning to `context` inside a struct literal is rejected. [@jblow-stream-2026-02-05-value, 0:43:30] The default metaprogram rejects any `-context_size` value above `CONTEXT_SIZE_MAX` or below `size_of(Context_Base)`. [@jblow-stream-2025-07-14-compiler-game-programming, 0:03:18] Additions are rejected once the context is locked. [@jblow-stream-2022-01-14-dangerous-threads-crew-starring-casey-white, 0:59:26] The compiler reports an error when `push_context` is marked `defer pop` outside any block. [@jblow-stream-2025-02-23-christmas-compiler-cleanup-club, 3:49:00] If the context fails to compile, compilation of the program stops. [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 1:50:04]
