# The context and allocators

Jai has no garbage collector and no ownership checker. Memory a program asks for stays until the program gives it back. What Jai adds is the context: a value every procedure receives without declaring it, which carries the allocator, the logger and anything else you add. A caller can change where a whole call tree allocates, or where it logs, without that code taking a parameter for it.

## Pointers

`*T` is the type of a pointer to a `T`. `*x` takes the address of `x`, and `p.*` is the value `p` points at:

```jai
#import "Basic";

main :: () {
    x := 10;
    p := *x;

    p.* += 5;
    print("x is now %\n", x);

    nothing: *int;

    print("an empty pointer is null: %\n", nothing == null);
}
```

A pointer starts as `null`, like every other variable starts at zero. Reading through a null pointer stops a debug build with a message, instead of reading address zero.

`.` on a pointer to a struct reaches the struct's members, as `take_hit` did in [Structs, enums and unions](structs-and-enums.md). Pointers let a procedure change something it was given and refer to data that lives somewhere else.

## New and free

Local variables live until their block ends. Data that has to outlive the procedure that made it is allocated: `New(T)` makes a `T` with its starting values and returns a pointer, and `free` gives the memory back.

```jai
#import "Basic";

Node :: struct {
    value: int;
    next: *Node;
}

push :: (list: *Node, value: int) -> *Node {
    node := New(Node);
    node.value = value;
    node.next = list;
    return node;
}

main :: () {
    list: *Node;
    for 1..4 list = push(list, it * 10);

    node := list;
    while node {
        print("% ", node.value);
        node = node.next;
    }

    print("\n");

    while list {
        next := list.next;
        free(list);
        list = next;
    }
}
```

`push` returns memory its caller now owns, and the last loop frees each node. Forgetting that loop is a leak: harmless in a program this short, a slow growth in one that runs for days. [Testing](testing.md) shows how `jacket test` fails a test that leaks, and [Memory safety and the linter](memory-safety.md) shows what `jacket lint` finds without running anything.

`NewArray(n, T)` allocates an array of `n` values, and `array_free` releases it. Freeing memory and then using it is the other classic bug, and a debug build can catch some of it; the linter catches more.

## The context

Every procedure receives a hidden value called `context`. It carries what most code needs but should not have to pass around by hand: the allocator, the logger, the temporary storage, and the current thread's index. `New`, `array_add`, `sprint` and the rest allocate with `context.allocator`.

`push_context` and `push_allocator` change it for a block and everything that block calls, then put it back:

```jai
#import "Basic";

main :: () {
    log("this goes to the default logger");

    quiet := context;
    quiet.logger = (message: string, data: *void, info: Log_Info) {
        print("[quiet] %\n", message);
    };

    push_context quiet {
        log("this goes to the replacement");
        helper();
    }

    log("and back to the default");
}

helper :: () {
    log("helper logs too, without knowing why");
}
```

`helper` takes no parameters and was written with no idea of what logger it would get. The caller chooses the logger, or the allocator, for code it does not control. The [implicit context reference](../language/context.md) lists every field and the exact rules.

For a single call, `,,` after the arguments overrides context fields for that call only. `sprint("...",, temp)` builds its string in temporary storage, because `temp` is an allocator and the bare form sets `context.allocator`; `allocator = temp` spells the field out.

## Adding to the context

`#add_context` at file level adds a field to the context of the whole program, with a starting value. Every procedure can read and change it, and a change is seen by everything called afterwards. Paired with `defer`, that gives a dynamically scoped variable:

```jai
#import "Basic";

#add_context indent: int;

show :: (text: string) {
    for 1..context.indent print("  ");
    print("%\n", text);
}

visit :: (depth: int) {
    show(tprint("level %", depth));
    if depth == 3 return;

    context.indent += 1;
    defer context.indent -= 1;
    visit(depth + 1);
}

main :: () {
    visit(1);
    show(sprint("back at indent %", context.indent,, temp));
}
```

`show` never takes the indent as a parameter. A library can add a field this way for its own state, such as a profiler's current zone, without changing the signatures of the procedures between where it is set and where it is read.

## Allocators

An allocator is a procedure and a pointer to its data. Swapping `context.allocator` changes where all allocations in a block go. This one counts them before passing each request on to the default allocator:

```jai
#import "Basic";

counting :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    calls := cast(*int) data;
    if mode == .ALLOCATE || mode == .RESIZE calls.* += 1;
    return context.default_allocator.proc(mode, size, old_size, old_memory, context.default_allocator.data);
}

main :: () {
    calls := 0;

    {
        push_allocator(.{ counting, *calls });

        numbers: [..] int;
        for 1..1000 array_add(*numbers, it);
        array_free(numbers);
    }

    print("adding 1000 numbers asked for memory % times\n", calls);
}
```

The array grows by doubling, so a thousand adds need only a handful of allocations. The standard library has allocators for common patterns, such as a pool that frees everything at once ([Pool](../../stdlib/Pool)) and an arena ([Extensions/Frame_Arena](../extensions/frame-arena.md)).

## Temporary storage

Many allocations only need to live a short while: a formatted message, a list built to be searched once. Temporary storage is a big block handed out from the front and reset all at once, so there is nothing to free one by one. `tprint` formats into it, `talloc` allocates from it, and `push_allocator(temp)` sends a whole block's allocations there.

```jai
#import "Basic";

label :: (n: int) -> string {
    return tprint("item #%", n);
}

main :: () {
    for frame: 1..3 {
        for 1..2 print("frame %: %\n", frame, label(it));

        // Everything tprint made this frame goes at once.
        reset_temporary_storage();
    }
}
```

The program decides when temporary storage is reset: once per frame in a game, once per request in a server. A string from `tprint` that is kept past the reset points at memory that will be reused, which is the bug `jacket lint` reports as `temp_storage_escape` ([Memory safety and the linter](memory-safety.md)). To keep such a string, copy it with `copy_string`, which uses `context.allocator`.

Reference: [context](../language/context.md), the [default allocator](../stdlib/default-allocator.md) and the [memory debugger](../stdlib/memory-debugger.md).
