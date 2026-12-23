# Stack traces

While a program runs, interpreted or compiled, `context.stack_trace` points at a linked list of `Stack_Trace_Node`s with the innermost procedure first. `print_stack_trace`, failed assertions and the memory debugger's leak reports all read it.

The list lives on the stack, so to keep a trace past the call you're in, copy it with `pack_stack_trace`:

```jai
#import "Basic";

where_am_i :: () {
    trace := pack_stack_trace();
    defer free(trace.data);

    for trace print("% (line %)\n", it.info.name, it.line_number);
}

load_level :: () {
    where_am_i();
}

main :: () {
    load_level();
}
```

```text
pack_stack_trace (line 9)
where_am_i (line 4)
load_level (line 11)
main (line 15)
```

The first entry is the helper's own frame, with a line number from inside the standard library. The result is one allocation from Basic's allocator, and its `next` pointers point within it, so it stays valid after the procedures in it have returned. Inline and `#no_debug` procedures have no frame, and with stack traces turned off the result is empty. A second overload takes a node and copies exactly the chain that starts there.
