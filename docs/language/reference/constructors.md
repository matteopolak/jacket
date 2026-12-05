# Constructors and destructors

Struct constructors and destructors and when they run.

## Declaration

A constructor is a procedure declared by the user that may perform arbitrary actions. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 1:17:44] Each struct takes no more than one constructor and no more than one destructor. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:37:00] [@jblow-2017-07-10-constructors-destructors, 0:15:00]

Constructors and initializers are distinct: the user specifies a constructor, and the compiler generates an initializer. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 2:28:55] [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 2:46:52] Constructors occupy separate slots, so introspection can tell compiler-generated ones apart from user-written ones. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 4:22:10] Copy constructors are not part of the language. [@jblow-stream-2021-05-02-editing-text-files, 6:10:53]

A constructor declared without parameters serves as the default constructor. [@jblow-stream-2020-07-23-compiler-working-stuff, 0:16:02] A constructor that takes more than one argument also gets a companion that accepts a single argument, fills in the defaults, and calls the original. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:09:05] [@jblow-2017-07-10-constructors-destructors, 0:47:05]

## Invocation

Declaring a value on the stack runs its constructor automatically. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:55:53] [@jblow-2017-07-10-constructors-destructors, 0:33:52] The compiler calls a constructor with a pointer that refers to the object being built. [@jblow-2017-07-10-constructors-destructors, 0:32:03] [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:22:31] Return values from constructors and destructors are discarded. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:22:06] [@jblow-2017-07-10-q-constructors-destructors, 0:01:42]

A constructor may also be invoked as an ordinary procedure after the object is constructed. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:51:37] [@jblow-2017-07-10-constructors-destructors, 0:29:32] Running a struct's constructor also invokes the constructors of its substructs, which run before its own. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:11:59] [@jblow-2017-07-10-constructors-destructors, 0:35:11]

## Arrays

Constructors run for each element of an array declared on the stack, including multidimensional arrays. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:56:01] [@jblow-2017-07-10-constructors-destructors, 0:34:01] Requesting `constructor of` on an array type lets the compiler build a constructor for that type on demand. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 2:26:19] No array constructor is built for an element type that has no constructor. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 2:26:49]

## The construct operation

The `construct` operation runs an initializer when one exists, and otherwise sets the value to zero; the constructor runs afterwards. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 1:56:03] For an array operand, `construct` handles every element by invoking each element's initializer and constructor. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 4:26:31]

```jai
construct(memory_type_of a)
```

The operations `construct` and `delete` accept values of any type. [@jblow-2017-07-10-constructors-destructors, 0:22:36]

## Heap allocation with new

The `new` name refers to a procedure rather than a macro, and the type it receives must be known at compile time. [@jblow-stream-2019-01-29-compiler-programming-7, 0:27:50] [@jblow-stream-2019-01-29-compiler-programming-7, 0:27:32] The `new` procedure from the standard library allocates memory on the heap, initializes the value, and runs its constructor. [@jblow-stream-2019-09-04-compiler-bug-divestment-program, 0:17:50] [@jblow-2017-07-10-constructors-destructors, 0:33:48] [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:55:53] Freeing that memory is left to the caller. [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:55:04] When a custom allocator has been set, `new` uses it. [@jblow-2016-03-04-demo-code-modification, 0:21:54]

## Destructors

A destructor runs when control reaches the end of the enclosing scope. [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 3:24:28] A destructor also runs at scope end when the value was freed manually. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:23:37] Running a destructor is separate from freeing memory, so memory can be released without running the destructor. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:12:30] `delete` runs the struct's destructor when one exists, and then frees the pointer. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:44:33]

## Global constructors

Global constructors run in no fixed order. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:31:02] [@jblow-2017-07-10-q-constructors-destructors, 0:10:37]

## Errors

A type mismatch in a constructor is reported without naming the site where construction happens. [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 4:24:49]
