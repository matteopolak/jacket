# Constructors and destructors

Struct constructors and destructors and when they run.

## Constructors and initializers

A constructor is a procedure that the user declares, and it can perform arbitrary actions. An initializer is compiler-generated, while a constructor is user-specified, so the two are different things. [@jblow-stream-2019-01-29-compiler-progress-report-demo, 1:17:44] [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 2:46:52] [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 2:28:55]

The compiler always generates a constructor for a struct. Constructor slots are separate, so program introspection can distinguish compiler-generated constructors from user-specified ones. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 2:28:37] [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 4:22:10]

## Declaring constructors

### Declaration and arguments

A struct can specify at most one destructor. The constructor receives a pointer to the value it constructs. If a constructor has more than one argument, the compiler also generates a one-argument forwarding constructor that fills in the defaults and calls the original constructor. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:37:00] [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:22:31] [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:09:05]

### Default constructors

A constructor that takes no parameters is the default constructor. Declaring a constructor disables the default constructor. Jai does not have copy constructors. [@jblow-stream-2020-07-23-compiler-working-stuff, 0:16:02] [@jblow-stream-2020-07-23-compiler-working-stuff, 0:19:49] [@jblow-stream-2021-05-02-editing-text-files, 6:10:53]

### Errors

Declaring multiple constructors is an error when the compiler cannot disambiguate the procedure call. When a constructor has a type mismatch, the compiler does not report the construction site. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:22:55] [@jblow-stream-2019-01-29-saturday-night-compiler-improvement-stream-party, 4:24:49]

## Invocation

A constructor can be called like an ordinary procedure after construction. Constructor and destructor invocation ignores procedure return values. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:51:37] [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:22:06]

## Construction

### Automatic construction and `construct`

A constructor runs automatically only when an object is declared on the stack. `construct` is polymorphic and can run on any type. It runs a struct's initializer when one exists, and otherwise sets the memory to zero. The constructor runs after that step. For a struct, the initializer and constructor are inlined at the construction site. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:55:53] [@jblow-2017-07-10-constructors-destructors, 0:22:36] [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 1:56:03] [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:44:07]

### `new`

`new` is not a macro and is not a built-in language construct; it is a procedure whose type must be known at compile time. `new` uses a custom allocator when one has been set. It allocates on the heap, initializes the value, and runs the constructor, and the caller must free the memory. [@jblow-stream-2019-01-29-compiler-programming-7, 0:27:50] [@jblow-stream-2019-01-29-compiler-programming-7, 0:27:32] [@jblow-2017-08-04-slideshow-program-part-2-input-handling, 0:07:45] [@jblow-2016-03-04-demo-code-modification, 0:21:54] [@jblow-stream-2019-09-04-compiler-bug-divestment-program, 0:17:50] [@steven-mccauley-2026-11-22-learning-jai-programming-episode-5, 0:55:04]

### Arrays

A constructor runs for each element of an array declared on the stack, including the elements of multidimensional arrays. `construct` on an array runs the element constructor and initializer for each element. [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:56:01] [@jblow-2017-07-10-constructors-destructors, 0:34:01] [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 4:26:31]

```jai
construct(memory_type_of a)
```

When `constructor of` is requested for an array type, the compiler builds an array constructor on demand. The compiler does not build an array constructor when the element type has no constructor. [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 2:26:19] [@jblow-stream-2019-01-29-christmastream-compiler-programming-1, 2:26:49]

### Order of construction

A struct's constructor calls the constructors of its substructs, and those run before the containing struct's constructor. Global constructors run in an arbitrary order. [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:11:59] [@jblow-2017-07-10-constructors-destructors, 0:35:11] [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:31:02]

## Destruction

### Destructors

A destructor runs at the end of the scope in which its object is declared, including when the value has already been released manually. Destructor code is separate from memory deallocation, so memory can be released without calling the destructor, and calling a destructor does not free memory. [@valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part, 3:24:28] [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:23:37] [@jblow-stream-2019-01-29-demo-constructors-destructors, 1:12:30] [@jblow-2017-07-10-constructors-destructors, 0:50:30]

### `delete`

`delete` is polymorphic and can run on any type. When applied to a pointer, it inlines the struct's destructor if one exists, and then frees the pointer. [@jblow-2017-07-10-constructors-destructors, 0:22:36] [@jblow-stream-2019-01-29-demo-constructors-destructors, 0:44:33]
