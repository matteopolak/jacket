# The context and allocators

The implicit `context`, `push_context`, allocators and temporary storage.

## The implicit context

The compiler starts the program’s context before the program runs, and the context can be modified. [@jblow-stream-2019-01-29-compiler-work, 3:56:26] [@jblow-2020-12-06-q-programming-language-beta-users, 0:26:53]

The context starts with the members in `Context_Base`, and procedures can add declarations to it with `#add_context`. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:44:30] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:45:34]

The main program and its modules can add items to the context before the compiler finishes deciding its contents. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:46:10] [@jblow-stream-2020-07-23-compiler-pro-gramming-pipeline-cleanup-stuff, 1:53:25]

A Jai procedure that is neither a C method nor a `no_context` method receives the implicit context as its first parameter. [@raphael-luba-2023-11-16-jai-compiler-figuring-out-wasm-situation, 0:35:26] [@reddit-2025-10-16-do-you-know-how-implicit-context-njtvsry]

A context can be stored anywhere, and code that uses it receives a pointer to it. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 1:20:09]

A new context is active inside the braces of its push, and the previously active context is restored when the braces close. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 1:18:43]

## Allocators

Programs can add their own allocators to the context, and `context.allocator` can be called directly to obtain memory. [@jblow-2020-12-06-q-programming-language-beta-users, 2:48:09] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:22:57]

The standard memory allocator obtains memory through `context.allocator`. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 0:21:19]

The `new` operation uses a custom allocator when one has been set. [@jblow-2016-03-04-demo-code-modification, 0:21:54]

## Temporary storage

Temporary storage lives in the context and is stored separately for each thread. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 2:44:26] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:28:11]

A program can create multiple temporary storages and can reset them under its control. [@valigo-2025-11-23-opengl-work-will-continue-until-morale, 0:42:58] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:33:38]

Temporary storage allocations can be returned from a procedure, unlike stack allocations, which are destroyed when the procedure returns. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:35:10]

Temporary storage is unsuitable for data that must remain available beyond its intended lifetime or be accessed from another thread. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:30:21]

Pointers to temporary storage should not be passed between threads. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 3:29:47]

A temporary allocator uses a linear allocation strategy that advances a pointer when free memory is available, and individual allocations cannot be freed. [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 2:50:42] [@jblow-stream-2020-07-23-compiler-lets-documenting-2, 2:53:06]

A program can use a temporary allocator with behavior different from the default temporary allocator. [@jblow-2020-12-06-q-programming-language-beta-users, 2:49:04]
