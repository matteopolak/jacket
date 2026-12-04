# The context and allocators

The implicit `context`, `push_context`, allocators and temporary storage.

## The implicit context

The compiler starts the program’s context before the program runs, and the context can be modified. [@stream-archives-90, 3:56:26] [@jblow-talks-4, 0:26:53]

The context starts with the members in `Context_Base`, and procedures can add declarations to it with `#add_context`. [@stream-archives-78, 0:44:30] [@stream-archives-78, 0:45:34]

The main program and its modules can add items to the context before the compiler finishes deciding its contents. [@stream-archives-78, 0:46:10] [@stream-archives-16, 1:53:25]

A Jai procedure that is neither a C method nor a `no_context` method receives the implicit context as its first parameter. [@community-videos-12, 0:35:26] [@reddit-83]

A context can be stored anywhere, and code that uses it receives a pointer to it. [@stream-archives-78, 1:20:09]

A new context is active inside the braces of its push, and the previously active context is restored when the braces close. [@stream-archives-78, 1:18:43]

## Allocators

Programs can add their own allocators to the context, and `context.allocator` can be called directly to obtain memory. [@jblow-talks-4, 2:48:09] [@stream-archives-78, 0:22:57]

The standard memory allocator obtains memory through `context.allocator`. [@stream-archives-78, 0:21:19]

The `new` operation uses a custom allocator when one has been set. [@jblow-talks-1, 0:21:54]

## Temporary storage

Temporary storage lives in the context and is stored separately for each thread. [@stream-archives-78, 2:44:26] [@stream-archives-78, 3:28:11]

A program can create multiple temporary storages and can reset them under its control. [@community-videos-10, 0:42:58] [@stream-archives-78, 3:33:38]

Temporary storage allocations can be returned from a procedure, unlike stack allocations, which are destroyed when the procedure returns. [@stream-archives-78, 3:35:10]

Temporary storage is unsuitable for data that must remain available beyond its intended lifetime or be accessed from another thread. [@stream-archives-78, 3:30:21]

Pointers to temporary storage should not be passed between threads. [@stream-archives-78, 3:29:47]

A temporary allocator uses a linear allocation strategy that advances a pointer when free memory is available, and individual allocations cannot be freed. [@stream-archives-78, 2:50:42] [@stream-archives-78, 2:53:06]

A program can use a temporary allocator with behavior different from the default temporary allocator. [@jblow-talks-4, 2:49:04]
