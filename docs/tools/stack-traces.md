# Stack traces

While a program runs (under `jaic -interp` or compiled), `context.stack_trace` points at a linked list of `Stack_Trace_Node`s, innermost procedure first. `print_stack_trace`, assertion failures and the memory debugger's leak reports read it.

## Capturing a trace

`pack_stack_trace()` copies the current chain: its own helper frame, then its caller and the caller's ancestors. Inline and `#no_debug` procedures have no frame. With tracing disabled the result is empty. The explicit-node overload copies exactly the chain you pass.

```jai
trace := pack_stack_trace();
defer free(trace.data);
// trace[0].info.name is "pack_stack_trace" when tracing is enabled.
```

The copied `next` pointers point into the returned allocation, so the trace stays valid after the captured procedures return; procedure-info records belong to the program. The helper is in `stdlib/Basic/stack-traces.jai` and uses Basic's allocator. Test changes with the real-chain regression in `stack-capture-frame.jai` and the synthetic-chain test in `stdlib/Basic/tests/stack-traces.jai`.
