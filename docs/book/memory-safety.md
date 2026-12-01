# Memory safety and the linter

With [manual memory](memory.md), lifetimes are the program's to track. `jacket lint` follows pointers through your program and reports the ones used after their memory is gone: freed blocks, reset temporary storage, returned stack frames and arrays that moved when they grew. It also reports allocations nobody frees. The rules are in [jailint](../tools/jailint.md#lifetime-rules).

## What it catches

| Rule | Bug | Default |
| --- | --- | --- |
| `use_after_free` | memory read after it was freed or its temporary storage was reset | deny |
| `double_free` | the same memory freed twice | deny |
| `returned_local_address` | a pointer to a local returned from its procedure | deny |
| `pointer_into_resizable` | a pointer into a `[..]` array kept across a call that grows it | warn |
| `leaked_allocation`, `leaked_temporary` | an allocation nothing frees | warn |
| `remove_in_for` | a removal inside `for` that skips the next element | warn |
| `temp_storage_escape` | temporary storage kept in a global or returned | allow |
| `pointer_lifetime` | the general rule: also moves, removals and workers | allow |

## Temporary storage that outlives a reset

A helper returns an error whose text it built with `tprint`. The caller resets temporary storage and then prints the error:

```jai fragment
// reset/main.jai
#import "Basic";

Err :: struct {
    message: string;
}

check :: (n: int) -> Err {
    return .{ message = tprint("bad %", n) };
}

main :: () {
    e := check(3);
    reset_temporary_storage();
    print("%\n", e.message);
}
```

```console cwd=../examples/memory-safety/reset
$ jacket lint main.jai
error[use_after_free]: `e.message` is used after its temporary storage was reset
  --> main.jai:14:18
   |
12 |     e := check(3);
   |          -------- storage derived here
13 |     reset_temporary_storage();
   |     ------------------------- storage invalidated here
14 |     print("%\n", e.message);
   |                  ^^^^^^^^^
   |
   = help: use it before the reset, or copy it into owned storage before resetting
   = note: `use_after_free` is `deny` by default
   = note: see https://jacket.matteopolak.com/lint-rules/use_after_free

jailint: 1 error and 0 warnings in 1 file (1 program checked)
```

`check` has no annotation saying it returns temporary storage: the linter reads its body. That works through any number of calls, through struct fields and through wrappers. A `destroy :: (n: *Node) { free(n); }` frees its argument as far as the linter is concerned, with no note.

Fix it by printing before the reset, or by building the message with `sprint` and freeing it when you are done.

## Addresses of locals

```jai fragment
// locals/main.jai
first_char :: (s: string) -> *u8 {
    buffer: [16] u8;
    buffer[0] = s[0];
    return *buffer[0];
}
```

```console cwd=../examples/memory-safety/locals
$ jacket lint main.jai
error[returned_local_address]: this returns the address of the local `buffer`, which is gone once the procedure returns
  --> main.jai:4:12
   |
 4 |     return *buffer[0];
   |            ^^^^^^^^^^
   |            ---------- stack storage borrowed here
   |
   = help: return the value itself, take the memory from an allocator (`New`, `alloc`), or have the caller pass the place to fill
   = note: `returned_local_address` is `deny` by default
   = note: see https://jacket.matteopolak.com/lint-rules/returned_local_address

jailint: 1 error and 0 warnings in 1 file (1 program checked)
```

## Allocations nobody frees

```jai fragment
// leaks/main.jai
#import "Basic";

greeting :: (name: string) -> string {
    return sprint("hello, %", name);
}

main :: () {
    if greeting("ada").count > 3 print("long\n");
}
```

```console cwd=../examples/memory-safety/leaks
$ jacket lint main.jai
warning[leaked_temporary]: the memory `greeting` allocates is only measured and never freed
  --> main.jai:8:8
   |
 8 |     if greeting("ada").count > 3 print("long\n");
   |        ^^^^^^^^^^^^^^^
   |
   = help: keep it in a local and `defer free` it, or use a temporary-storage procedure such as `tprint`
   = note: `leaked_temporary` is `warn` by default
   = note: see https://jacket.matteopolak.com/lint-rules/leaked_temporary

jailint: 0 errors and 1 warning in 1 file (1 program checked)
```

`greeting` allocates because `sprint` does. Pass `,, temp` (`greeting("ada",, temp)`) when the result is only looked at.

## Must and strict

By default a lint fires only when the bug happens on **every** path. That keeps it quiet, at the cost of missing bugs that need a particular branch. Strict mode also reports what **may** happen: a free on one branch, an `array_add` that moves the array only when it is full, a foreign procedure that could keep what you pass it.

```toml
# jacket.toml
[lint.lifetimes]
mode = "strict"
```

or `jacket lint --lifetime-mode strict`. Here `names` grows only when `verbose` is set, so the default mode is quiet and strict reports it:

```jai fragment
// strict/main.jai
#import "Basic";

show :: (verbose: bool) {
    names: [..] string;

    array_add(*names, "ada");
    first := *names[0];

    if verbose array_add(*names, "grace");

    print("%\n", first.*);
}
```

```console cwd=../examples/memory-safety/strict
$ jacket lint --lifetime-mode strict main.jai
warning[pointer_into_resizable]: strict mode: `first` may outlive the storage or element it refers to along a bad path; shortest bad path shown (0 other bad paths)
  --> main.jai:11:18
   |
 7 |     first := *names[0];
   |              --------- pointer derived here
   ...
 9 |     if verbose array_add(*names, "grace");
   |        ------- shortest bad path takes this condition as true
   |                -------------------------- `names` storage invalidated here
   ...
11 |     print("%\n", first.*);
   |                  ^^^^^ pointer used here after its storage was invalidated
   |
  ::: <stdlib>/internal/basic/arrays.jai:30:15
   |
30 |     memory := allocator_call(array.allocator, .RESIZE, desired_items * element_size, array.allocated * element_size, array.data);
   |               ------------------------------------------------------------------------------------------------------------------ invalidation inferred through this call
   ...
42 |     array_reserve(array, capacity, element_size);
   |     -------------------------------------------- invalidation inferred through this call
   ...
84 |     maybe_grow(cast(*Resizable_Array) array, size_of(T));
   |     ---------------------------------------------------- invalidation inferred through this call
   |
  ::: <stdlib>/internal/basic/allocator-call.jai:8:15
   |
 8 |     result := allocator.proc(mode, size, old_size, old_memory, allocator.data);
   |               ---------------------------------------------------------------- invalidation inferred through this call
   |
   = help: take the pointer again after the array has grown, or keep the index instead
   = note: `pointer_into_resizable` is `warn` by default
   = note: see https://jacket.matteopolak.com/lint-rules/pointer_into_resizable

jailint: 0 errors and 1 warning in 1 file (1 program checked)
```

A strict finding shows one shortest path to the bug, with each branch it takes, and how many other paths lead there. Below it are the calls the effect was found through, down into `array_add`. Strict mode is noisier; use it on code that needs a higher bar, or run it now and then.

## When you still need a note

The linter reads bodies, so a procedure without one has to say what it does. Put the note after the declaration:

```jai fragment
ring_release :: (buffer: *void) #foreign ringlib; @FreesArgument
make_label   :: (n: s32) -> *u8 #foreign ringlib; @Allocates
```

The notes are listed in [declaration notes](../tools/jailint.md#declaration-notes). On a procedure with a body, effects the linter can work out are taken from the body and these notes are ignored. Notes for what a body can't show (an element sort, a logical "this frees part of its argument") still count.

## When it is wrong

Silence one finding with a comment and say why:

```jai fragment
// jailint: allow(pointer_into_resizable)  names was reserved for 16 above
print("%\n", first.*);
```

The linter stays quiet when it can't tell: a pointer passed through a procedure parameter it can't see into, a mutable global or a callback whose target it doesn't know proves nothing in the default mode. It does not look for data races between threads.
