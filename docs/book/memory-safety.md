# Memory safety and the linter

The calculator hands back its error message in memory from the context's allocator, and in [the memory chapter](memory.md) we pointed that allocator at temporary storage. Nothing in the language stops you from resetting that storage and printing the message afterwards. `jacket lint` is what notices. It follows pointers through your procedures, and into the ones they call, and reports memory that's used after it's gone.

## Used after a reset

Here two lines are in the wrong order:

```jai fragment program=../examples/memory-safety/reset/main.jai
main :: () {
    _, error := calculate("depth * 2", .[], .[],, allocator = temp);
    reset_temporary_storage();
    print("%\n", error);
}
```

```console cwd=../examples/memory-safety/reset fails
$ jacket lint main.jai
error[use_after_free]: `error` is used after its temporary storage was reset
   ╭─[main.jai:7:18]
 4 │ main :: () {
 5 │     _, error := calculate("depth * 2", .[], .[],, allocator = temp);
   ·                 ─────────────────────────────────────────────────── storage derived here
 6 │     reset_temporary_storage();
   ·     ───────────────────────── storage invalidated here
 7 │     print("%\n", error);
   ·                  ━━━━━
 8 │ }
   ╰─
   = help: use it before the reset, or copy it into owned storage before resetting
   = note: `use_after_free` is `deny` by default
   = note: see https://jacket.matteopolak.com/lint-rules/use_after_free

× lint found problems in 1 file (1 program checked)  1 error
```

Nothing told the linter that `calculate` returns a string allocated from temporary storage. It read the body of `calculate`, and of the procedures that build the message, which is why there are no lifetime annotations to write or keep up to date.

The same analysis catches memory that is read or freed again after `free`, a pointer into a `[..]` array that was kept while the array grew and moved, and a `for` loop that removes elements and skips one as a result.

## Addresses of locals

The older mistake of returning a pointer into your own stack frame is an error too:

```jai fragment program=../examples/memory-safety/locals/main.jai
first_char :: (s: string) -> *u8 {
    buffer: [16] u8;
    buffer[0] = s[0];
    return *buffer[0];
}
```

```console cwd=../examples/memory-safety/locals fails
$ jacket lint main.jai
error[returned_local_address]: this returns the address of the local `buffer`, which is gone once the procedure returns
   ╭─[main.jai:4:12]
 3 │     buffer[0] = s[0];
 4 │     return *buffer[0];
   ·            ━━━━━━━━━━
   ·            ────────── stack storage borrowed here
 5 │ }
   ╰─
   = help: return the value itself, take the memory from an allocator (`New`, `alloc`), or have the caller pass the place to fill
   = note: `returned_local_address` is `deny` by default
   = note: see https://jacket.matteopolak.com/lint-rules/returned_local_address

× lint found problems in 1 file (1 program checked)  1 error
```

## Allocations nobody frees

```jai fragment program=../examples/memory-safety/leaks/main.jai
greeting :: (name: string) -> string {
    return sprint("hello, %", name);
}

main :: () {
    if greeting("ada").count > 3 print("long\n");
}
```

```console cwd=../examples/memory-safety/leaks warns
$ jacket lint main.jai
warning[leaked_temporary]: the memory `greeting` allocates is only measured and never freed
   ╭─[main.jai:8:8]
 7 │ main :: () {
 8 │     if greeting("ada").count > 3 print("long\n");
   ·        ━━━━━━━━━━━━━━━
 9 │ }
   ╰─
   = help: keep it in a local and `defer free` it, or use a temporary-storage procedure such as `tprint`
   = note: `leaked_temporary` is `warn` by default
   = note: see https://jacket.matteopolak.com/lint-rules/leaked_temporary

✓ linted 1 file (1 program checked)  1 warning
```

`greeting` allocates because `sprint` does, and the caller only measures the result. Passing `,, temp` or using `tprint` would settle it.

## Must and strict

By default, a lifetime rule reports a bug only when it happens on every path through the code. That keeps the linter quiet enough to leave on, and it means some real bugs get through. This loop keeps the last error around to print at the end:

```jai fragment program=../examples/memory-safety/strict/main.jai
    for lines {
        _, error := calculate(it, .[], .[],, allocator = temp);
        if error failed = error;

        reset_temporary_storage();
    }

    if failed print("%\n", failed);
```

Whether `failed` points at reclaimed memory depends on whether any line was wrong, so the default mode says nothing. Strict mode reports what may happen:

```console cwd=../examples/memory-safety/strict fails
$ jacket lint --lifetime-mode strict main.jai
error[use_after_free]: strict mode: `failed` may be used after release along a bad path; shortest bad path shown (infinitely many additional bad walks through a loop)
   ╭─[main.jai:15:8]
 7 │
 8 │     for lines {
   ·         ───── shortest bad path takes this condition as false
 9 │         _, error := calculate(it, .[], .[],, allocator = temp);
   ·                     ────────────────────────────────────────── storage derived here
10 │         if error failed = error;
   ·            ───── shortest bad path takes this condition as true
11 │
12 │         reset_temporary_storage();
   ·         ───────────────────────── storage invalidated here
13 │     }
14 │
15 │     if failed print("%\n", failed);
   ·        ━━━━━━
16 │ }
   ╰─
   = help: use it before the reset, or copy it into owned storage before resetting
   = note: `use_after_free` is `deny` by default
   = note: see https://jacket.matteopolak.com/lint-rules/use_after_free

error[use_after_free]: strict mode: `failed` may be used after release along a bad path; shortest bad path shown (infinitely many additional bad walks through a loop)
   ╭─[main.jai:15:28]
 7 │
 8 │     for lines {
   ·         ───── shortest bad path takes this condition as false
 9 │         _, error := calculate(it, .[], .[],, allocator = temp);
   ·                     ────────────────────────────────────────── storage derived here
10 │         if error failed = error;
   ·            ───── shortest bad path takes this condition as true
11 │
12 │         reset_temporary_storage();
   ·         ───────────────────────── storage invalidated here
13 │     }
14 │
15 │     if failed print("%\n", failed);
   ·                            ━━━━━━
   ·        ────── shortest bad path takes this condition as true
16 │ }
   ╰─
   = help: use it before the reset, or copy it into owned storage before resetting
   = note: `use_after_free` is `deny` by default
   = note: see https://jacket.matteopolak.com/lint-rules/use_after_free

× lint found problems in 1 file (1 program checked)  2 errors
```

Each report shows the shortest path to the problem, with the way every condition on it went. Strict mode also assumes less about code it can't see into, such as foreign procedures, so expect some findings that turn out to be fine. You can run it now and then, or turn it on for a whole project:

```toml
# jacket.toml
[lint.lifetimes]
mode = "strict"
```

## What the linter can't see

A procedure with no body, such as a foreign one, leaves nothing to read. A note after the declaration says what it does with memory:

```jai fragment
ring_release :: (buffer: *void) #foreign ringlib; @FreesArgument
make_label   :: (n: s32) -> *u8 #foreign ringlib; @Allocates
```

[Declaration notes](../tools/jailint.md#declaration-notes) lists them. When the linter is wrong about your code, you can silence that one finding, preferably saying why:

```jai fragment
// jailint: allow(pointer_into_resizable)  names was reserved for 16 above
print("%\n", first.*);
```

A clean run is not a proof. Where the linter can't tell what happens to a pointer it mostly stays quiet, and it doesn't look for data races between threads at all. [jailint](../tools/jailint.md#lifetime-rules) describes each rule and its default level.
