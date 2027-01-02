# Constructors and destructors

Structs have no constructors or destructors, so default values, ordinary procedures and `defer` take their place.

## Initialization

The language has no constructors: a `#constructor` in a struct does not compile. A struct variable starts with its members' default values, or zero, and `New` allocates a value on the heap and initializes it the same way. A struct that needs more setup has an ordinary procedure that the program calls.

```jai
Buffer :: struct {
    capacity := 16;
    data: *u8;
}

init :: (b: *Buffer) {
    b.data = alloc(b.capacity);
}
```

## Cleanup

The language has no destructors either: a `#destructor` does not compile, and nothing runs on its own when a variable goes out of scope. Release resources with a procedure, usually in a [`defer`](../statements/defer.md). `new` and `delete` are not keywords; `New` and `free` are ordinary procedures.

## Constructors in early talks

Early talks showed constructors and destructors: procedures declared by the user, kept apart from the initializers that the compiler generates, with a destructor running at the end of its object's scope.[1][2][3][4] They are not part of the language.

[1]: @jblow-stream-2019-01-29-compiler-progress-report-demo 1:17:44
[2]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 2:46:52
[3]: @jblow-stream-2019-01-29-christmastream-compiler-programming-1 2:28:55
[4]: @valigo-2025-02-12-jai-enterprizzze-xml-opengl-edition-part 3:24:28
