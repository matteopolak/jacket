# Lint rules

The 115 rules `jailint` and `jaic` check, by category. [jailint](../tools/jailint.md) says how to run it, configure rules and silence a finding.

A rule's category sets its default level. Name a category wherever a rule name works (`[lint.rules]`, `-W`, `// jailint: allow(...)`). The compiler's warnings are reported too and take levels and `// jailint: allow(...)` comments the same way, by code (`format-extra-argument`, `deprecated_use`), or all at once as `compiler`. A rule that an editor fades or strikes through says so on its page.

| Category | Default | What |
| --- | --- | --- |
| [`correctness`](#correctness) | deny | code that is wrong: it does not do what it says |
| [`suspicious`](#suspicious) | warn | code that is most likely wrong, or does nothing |
| [`complexity`](#complexity) | warn | code that says something in a roundabout way |
| [`style`](#style) | warn | code that works but is not written the usual way |
| [`perf`](#perf) | warn | code that could be faster |
| [`pedantic`](#pedantic) | allow | stricter checks with more false positives |
| [`restriction`](#restriction) | allow | checks that forbid things a project may choose to avoid |

## Correctness

Code that is wrong: it does not do what it says. Default: `deny`.

### absurd_comparison

Finds a comparison an unsigned value always passes or fails (`u >= 0`).

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

countdown :: (n: u32) {
    i := n;
    while i >= 0 {
        print("%\n", i);
        i -= 1;
    }
}

main :: () {
    countdown(3);
}
```

```diagnostic
error[absurd_comparison]: `i >= 0` is always `true`
  --> example.jai:5:11
   |
 5 |     while i >= 0 {
   |           ^^^^^^
   |
help: `u32` is unsigned and holds nothing below 0; compare with a signed value, or drop the check
   |
 5 ~     while true {
   |
   = note: `absurd_comparison` is `deny` by default
```

```jai fixed
#import "Basic";

countdown :: (n: u32) {
    i := n;
    while i > 0 {
        print("%\n", i);
        i -= 1;
    }
}

main :: () {
    countdown(3);
}
```

An unsigned value is never below zero, so `u >= 0`, `u < 0` and their relatives is always true or always false, and counting down an unsigned `i` with `while i >= 0` never stops. The same goes for the bottom of a signed type (`s8 < -128`). Only the low end is checked.

### almost_swapped

Finds `a = b; b = a;`, a swap that sets both to `b`.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

main :: () {
    a := 1;
    b := 2;

    a = b;
    b = a;

    print("% %\n", a, b);
}
```

```diagnostic
error[almost_swapped]: this sets both `a` and `b` to `b`
  --> example.jai:7:5
   |
 7 |     a = b;
   |     ^^^^^^
   |
help: to swap them, write `a, b = b, a;`
   |
 7 -     a = b;
 8 -     b = a;
 7 +     a, b = b, a;
   |
   = note: `almost_swapped` is `deny` by default
```

```jai fixed
#import "Basic";

main :: () {
    a := 1;
    b := 2;

    tmp := a;

    a = b;
    b = tmp;

    print("% %\n", a, b);
}
```

Reports two consecutive statements that look like an attempted swap, `a = b; b = a;`, where both sides have the same type and no side effects. The second statement copies the value the first one has just written, so nothing is swapped.

### bad_bit_mask

Finds a mask test that can never match (`(x & 4) == 1`, `(x | 2) == 0`).

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

can_write :: (flags: u32) -> bool {
    return (flags & 4) == 1;
}

main :: () {
    print("%\n", can_write(5));
}
```

```diagnostic
error[bad_bit_mask]: `(flags & 4) == 1` is always `false`: `& 4` leaves only the bits of 4, and 1 has others
  --> example.jai:4:13
   |
 4 |     return (flags & 4) == 1;
   |             ^^^^^^^^^^^^^^^
   |
help: compare with the mask itself (`(x & m) == m`) or test for non-zero
   |
 4 ~     return false;
   |
   = note: `bad_bit_mask` is `deny` by default
```

```jai fixed
#import "Basic";

can_write :: (flags: u32) -> bool {
    return (flags & 4) != 0;
}

main :: () {
    print("%\n", can_write(5));
}
```

`x & m` only has bits of `m`, so it can never equal a constant with a bit outside `m`, and `x | m` always has all the bits of `m`, so it can never equal a constant that lacks one.

### defer_frees_returned

Finds `defer free(p);` followed by `return p;`, which hands back freed memory.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";
#import "String";

full_name :: (first: string) -> string {
    name := join(first, " Smith");
    defer free(name);
    return name;
}

main :: () {
    name := full_name("Ada");
    print("%\n", name);
}
```

```diagnostic
error[defer_frees_returned]: `name` is returned, but the `defer` above frees it
  --> example.jai:7:12
   |
 7 |     return name;
   |            ^^^^
   |
help: the deferred call runs after the value is returned: drop the `defer`, or return a copy
   |
 6 -     defer free(name);
   |
   = note: `defer_frees_returned` is `deny` by default
```

```jai fixed
#import "Basic";
#import "String";

full_name :: (first: string) -> string {
    name := join(first, " Smith");
    return name;
}

main :: () {
    name := full_name("Ada");
    print("%\n", name);
    free(name);
}
```

Reports a `defer` that frees a local or parameter which is then returned. The `defer` has to be a single call that frees its first argument. `use_after_free` leaves that value to this rule, unless its own level is higher.

### double_free

Finds two calls that free the same variable with nothing in between (`free(p); free(p);`).

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

Node :: struct {
    value: int;
}

main :: () {
    node := New(Node);
    node.value = 3;
    print("%\n", node.value);

    free(node);
    free(node);
}
```

```diagnostic
error[double_free]: `node` is freed a second time
  --> example.jai:13:5
   |
 8 |     node := New(Node);
   |             --------- storage derived here
   ...
12 |     free(node);
   |     ---------- storage invalidated here
13 |     free(node);
   |     ^^^^^^^^^^
   |
help: remove the second call, or assign `node` a new value in between
   |
13 -     free(node);
   |
   = note: `double_free` is `deny` by default
```

```jai fixed
#import "Basic";

Node :: struct {
    value: int;
}

main :: () {
    node := New(Node);
    node.value = 3;
    print("%\n", node.value);

    free(node);
}
```

Reports a value that was freed or closed on every path and is then freed or closed again (`free(p); free(p);`, `close(f); close(f);`), following copies and wrappers. It is one of the [lifetime rules](../tools/jailint.md#lifetime-rules).

### element_count_as_bytes

Finds `memcpy(d, xs.data, xs.count)` with elements wider than a byte.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

copy_values :: (dest: [] s32, values: [] s32) {
    memcpy(dest.data, values.data, values.count);
}

main :: () {
    a: [4] s32;
    b := s32.[1, 2, 3, 4];
    copy_values(a, b);
    print("%\n", a);
}
```

```diagnostic
error[element_count_as_bytes]: `values.count` counts `s32` elements, but this argument is a number of bytes
  --> example.jai:4:36
   |
 4 |     memcpy(dest.data, values.data, values.count);
   |                                    ^^^^^^^^^^^^
   |
help: multiply by the element size: `values.count * size_of(s32)`
   |
 4 ~     memcpy(dest.data, values.data, values.count * size_of(s32));
   |
   = note: `element_count_as_bytes` is `deny` by default
```

```jai fixed
#import "Basic";

copy_values :: (dest: [] s32, values: [] s32) {
    memcpy(dest.data, values.data, values.count * size_of(s32));
}

main :: () {
    a: [4] s32;
    b := s32.[1, 2, 3, 4];
    copy_values(a, b);
    print("%\n", a);
}
```

Reports `xs.count` passed as the byte count of a `@TakesByteCount` procedure, such as `memcpy`, when the elements are wider than a byte. It only fires when `xs.data` is another argument of the same call, so that the count clearly describes that array.

### impossible_comparison

Finds comparisons of one integer that never pass together (`x > 5 && x < 3`).

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

is_live :: (code: int) -> bool {
    return code != 404 || code != 410;
}

main :: () {
    print("%\n", is_live(200));
}
```

```diagnostic
error[impossible_comparison]: `code != 404 || code != 410` is always `true`
  --> example.jai:4:12
   |
 4 |     return code != 404 || code != 410;
   |            ^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
help: every integer passes one of these comparisons: was `&&` meant?
   |
 4 ~     return code != 404 && code != 410;
   |
   = note: `impossible_comparison` is `deny` by default
```

```jai fixed
#import "Basic";

is_live :: (code: int) -> bool {
    return code != 404 && code != 410;
}

main :: () {
    print("%\n", is_live(200));
}
```

Reports comparisons that can't all hold. It only looks at integer expressions compared with integer literals, within one run of `&&` or `||`.

### min_max

Finds `min(0, max(100, x))`, a clamp that is always one bound.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

main :: () {
    volume := 140;
    volume = min(0, max(100, volume));
    print("%\n", volume);
}
```

```diagnostic
error[min_max]: this is always `0`: the bounds are swapped
  --> example.jai:5:14
   |
 5 |     volume = min(0, max(100, volume));
   |              ^^^^^^^^^^^^^^^^^^^^^^^^
   |
help: to keep a value between 0 and 100, write `clamp(value, 0, 100)`
   |
 5 ~     volume = clamp(volume, 0, 100);
   |
   = note: `min_max` is `deny` by default
```

```jai fixed
#import "Basic";

main :: () {
    volume := 140;
    volume = min(100, max(0, volume));
    print("%\n", volume);
}
```

Reports a minimum and maximum that contradict each other, so the result is constant. It needs literal bounds and procedures that pick the smaller or larger argument, such as the library's `min` and `max`.

### misrefactored_assign_op

Finds `a += a + b`, an update that applies the operator to `a` twice.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

main :: () {
    total := 10;
    price := 5;

    total += total + price;

    print("%\n", total);
}
```

```diagnostic
error[misrefactored_assign_op]: `total += total + ...` applies `+` to `total` twice
  --> example.jai:7:5
   |
 7 |     total += total + price;
   |     ^^^^^^^^^^^^^^^^^^^^^^
   |
help: `+=` already starts from `total`: write `total += price`
   |
 7 ~     total += price;
   |
   = note: `misrefactored_assign_op` is `deny` by default
```

```jai fixed
#import "Basic";

main :: () {
    total := 10;
    price := 5;

    total += price;

    print("%\n", total);
}
```

Reports `a op= a op b`, with the same operator on both sides and a side-effect-free target of a number type spelled the same in both places, which applies `a` twice. For `+ * & | ^` on integers it also covers `a op= b op a`.

### range_past_count

Finds `for i: 0..xs.count` indexing `xs[i]`, one past the end.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

main :: () {
    names := string.["a", "b", "c"];
    for i: 0..names.count {
        print("%\n", names[i]);
    }
}
```

```diagnostic
error[range_past_count]: `names.count` is one past the last index of `names`
  --> example.jai:5:15
   |
 5 |     for i: 0..names.count {
   |               ^^^^^^^^^^^
   |
help: ranges include their end: write `names.count - 1`
   |
 5 ~     for i: 0..names.count - 1 {
   |
   = note: `range_past_count` is `deny` by default
```

```jai fixed
#import "Basic";

main :: () {
    names := string.["a", "b", "c"];
    for i: 0..names.count - 1 {
        print("%\n", names[i]);
    }
}
```

Ranges include their end, so `0..xs.count` reads one past the last element. It stays quiet when the body mentions `xs.count`, which may be guarding the index.

### remove_in_for

Finds removing from an array while a `for` walks it forward.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

main :: () {
    xs: [..] int;

    array_add(*xs, 1, 2, 2, 3);

    for xs {
        if it == 2 array_unordered_remove_by_index(*xs, it_index);
    }

    print("%\n", xs);
}
```

```diagnostic
error[remove_in_for]: `array_unordered_remove_by_index` changes `xs` while this `for` walks it
  --> example.jai:9:20
   |
 8 |     for xs {
   |         -- this collection's cursor advances after removal
 9 |         if it == 2 array_unordered_remove_by_index(*xs, it_index);
   |                    ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
help: the element moved into the freed slot is skipped; use `remove it;` (or loop backwards with `for < xs`)
   |
 9 ~         if it == 2 remove it;
   |
   = note: `remove_in_for` is `deny` by default
```

```jai fixed
#import "Basic";

main :: () {
    xs: [..] int;

    array_add(*xs, 1, 2, 2, 3);

    for xs {
        if it == 2 remove it;
    }

    print("%\n", xs);
}
```

Removing the current element moves another into its slot, which the loop then steps past. It fires when a removal at the cursor reaches the loop's step on every path, a removal inferred through a wrapper included, and a `break`, a `return` or writing the index yourself stops it.

### returned_local_address

Finds `return *x;` with `x` a local, a pointer into a stack frame that is gone.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

Point :: struct {
    x, y: int;
}

origin :: () -> *Point {
    p: Point;
    return *p;
}

main :: () {
    p := origin();
    print("%\n", p.x);
}
```

```diagnostic
error[returned_local_address]: this returns the address of the local `p`, which is gone once the procedure returns
  --> example.jai:9:12
   |
 9 |     return *p;
   |            ^^
   |            -- stack storage borrowed here
   |
   = help: return the value itself, take the memory from an allocator (`New`, `alloc`), or have the caller pass the place to fill
   = note: `returned_local_address` is `deny` by default
```

```jai fixed
#import "Basic";

Point :: struct {
    x, y: int;
}

origin :: () -> *Point {
    p := New(Point);
    return p;
}

main :: () {
    p := origin();
    print("%\n", p.x);
    free(p);
}
```

Reports returning a pointer to a local, a parameter the procedure has its own copy of (a number, or a struct or array whose own address it takes), a `for` variable or a view of a local fixed array, following copies, fields and `Any`. Literals that the compiler keeps alive are fine.

### reversed_range

Finds a range whose start is above its end, which never runs.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

main :: () {
    for i: 10..0 {
        print("%\n", i);
    }
}
```

```diagnostic
error[reversed_range]: the range `10..0` is empty: ranges count up
  --> example.jai:4:12
   |
 4 |     for i: 10..0 {
   |            ^^^^^
   |
help: to count down, write `for < ...: 0..10`
   |
 4 ~     for < i: 0..10 {
   |
   = note: `reversed_range` is `deny` by default
```

```jai fixed
#import "Basic";

main :: () {
    for < i: 0..10 {
        print("%\n", i);
    }
}
```

Reports a forward range that runs backwards: integer literals with the start greater, or `xs.count-1..0`. Counting down is written `for < i: 0..10`. The fix changes behaviour, so only the editor offers it.

### string_literal_write

Finds a write into a string literal, which is read-only (`s := "abc"; s[0] = x;`).

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

main :: () {
    word := "hello";
    word[0] = #char "j";
    print("%\n", word);
}
```

```diagnostic
error[string_literal_write]: `word[0]` writes into a string literal: `word` still holds one, and literals are read-only
  --> example.jai:5:5
   |
 5 |     word[0] = #char "j";
   |     ^^^^^^^
   |
help: copy it where `word` is declared: `copy_string("hello")` (free the copy when done)
   |
 4 ~     word := copy_string("hello");
   |
   = note: `string_literal_write` is `deny` by default
```

```jai fixed
#import "Basic";

main :: () {
    word := copy_string("hello");
    word[0] = #char "j";
    print("%\n", word);
    free(word);
}
```

String literals are read-only and equal literals share storage, so writing into one is a runtime error in the interpreter and a crash in a native build.

### unconditional_recursion

Finds a procedure that calls itself on every path, so it never returns.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

Pool :: struct {
    slots: [..] int;
}

free :: (pool: *Pool) {
    array_free(pool.slots);
    free(pool);
}

main :: () {
    pool := New(Pool);
    free(pool);
}
```

```diagnostic
error[unconditional_recursion]: `free` calls itself on every path, so it never returns
  --> example.jai:9:5
   |
 9 |     free(pool);
   |     ^^^^
   |
   = help: if a different procedure was meant, give the call an argument that selects it (`free(cast(*void) p)`); otherwise end the recursion with a condition
   = note: `unconditional_recursion` is `deny` by default
```

```jai fixed
#import "Basic";

Pool :: struct {
    slots: [..] int;
}

free :: (pool: *Pool) {
    array_free(pool.slots);
    free(cast(*void) pool);
}

main :: () {
    pool := New(Pool);
    free(pool);
}
```

Reports a named procedure that calls itself on every path and so never returns. The usual cause is a rename: `free :: (pool: *Pool)` ending in `free(pool)` calls itself, where `free(cast(*void) pool)` would call the library's `free`. Overload resolution decides which procedure a call reaches, so a call that picks another overload isn't recursion.

It is reported when the first statement that can matter calls the procedure somewhere that always runs, with nothing returning before it and, for an `if`, both branches doing so. A call under `&&`, `||`, an `ifx` branch, a loop body or a `switch` case doesn't count, and polymorphic procedures and macros aren't checked.

### uninit_read

Finds a variable declared `= ---` read before anything is written to it.

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

sum :: (xs: [] int) -> int {
    total: int = ---;
    for xs total += it;
    return total;
}

main :: () {
    print("%\n", sum(int.[1, 2, 3]));
}
```

```diagnostic
error[uninit_read]: `total` is read here before anything is written to it
  --> example.jai:5:12
   |
 5 |     for xs total += it;
   |            ^^^^^
   |
help: `= ---` leaves `total` holding whatever was in memory: give it a value first, or drop the `= ---`
   |
 4 ~     total: int;
   |
   = note: `uninit_read` is `deny` by default
```

```jai fixed
#import "Basic";

sum :: (xs: [] int) -> int {
    total := 0;
    for xs total += it;
    return total;
}

main :: () {
    print("%\n", sum(int.[1, 2, 3]));
}
```

Reports a read of a variable declared `= ---` before anything is written to it (`x: int;` is zero and isn't reported). The first mention after the declaration in the same block decides, and a write anywhere, even inside an `if`, ends the check, so only straight-line reads are reported.

### use_after_free

Finds a variable read after a call freed it (`free(p); use(p);`, or a wrapper that frees).

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

Node :: struct {
    value: int;
}

main :: () {
    node := New(Node);
    node.value = 7;

    free(node);
    print("%\n", node.value);
}
```

```diagnostic
error[use_after_free]: `node` is used after the call above freed it
  --> example.jai:12:18
   |
 8 |     node := New(Node);
   |             --------- storage derived here
   ...
11 |     free(node);
   |     ---------- storage invalidated here
12 |     print("%\n", node.value);
   |                  ^^^^
   |
   = help: free it after its last use, or give it a new value before using it again
   = note: `use_after_free` is `deny` by default
```

```jai fixed
#import "Basic";

Node :: struct {
    value: int;
}

main :: () {
    node := New(Node);
    node.value = 7;

    print("%\n", node.value);
    free(node);
}
```

Reports a pointer read after every path to the read freed its storage, whether by `free(p)`, `array_reset(*xs)` with a pointer into `xs` still held, a wrapper that frees or a `defer` that has already run. Reading `xs.data` again after `array_free(xs)` or `free(xs.data)` counts too. It is one of the [lifetime rules](../tools/jailint.md#lifetime-rules).

### wrapping_constant

Finds a constant that wraps to the type the other operand gives it (`(0xffff_ffff - 40) / h`).

Category `correctness`, `deny` by default.

```jai example
#import "Basic";

bucket :: (id: s32) -> s32 {
    return id % 0x8000_0000;
}

main :: () {
    print("%\n", bucket(5));
}
```

```diagnostic
error[wrapping_constant]: constant `0x8000_0000` is 2147483648, which does not fit in `s32`: `%` uses it as -2147483648
  --> example.jai:4:17
   |
 4 |     return id % 0x8000_0000;
   |                 ^^^^^^^^^^^ `s32` comes from `id`
   |
help: to use 2147483648, compute in `s64` (`cast(s64) id`); to mean -2147483648, write -2147483648
   |
 4 ~     return cast(s64) id % 0x8000_0000;
   |
   = note: `wrapping_constant` is `deny` by default
```

```jai fixed
#import "Basic";

bucket :: (id: s32) -> s32 {
    return id % 0x7fff_ffff;
}

main :: () {
    print("%\n", bucket(5));
}
```

A constant takes the type of the other operand, even when its value is outside that type's range but fits its bits, so with `h: s32` the division `(0xffff_ffff - 40) / h` divides `-41` by `h`. It's reported for `/`, `%`, `/=`, `%=` and ordering comparisons, where the wrapped value changes the answer.

## Suspicious

Code that is most likely wrong, or does nothing. Default: `warn`.

### bitwise_precedence

Finds a bitwise operator that binds differently than in C (`1 << n - 1`).

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

low_bits :: (bits: int) -> int {
    return 1 << bits - 1;
}

main :: () {
    print("%\n", low_bits(4));
}
```

```diagnostic
warning[bitwise_precedence]: `<<` binds tighter than `-` in Jai, unlike in C
  --> example.jai:4:12
   |
 4 |     return 1 << bits - 1;
   |            ^^^^^^^^^^^^^
   |
help: `<<` binds first here: write `(1 << bits)`
   |
 4 ~     return (1 << bits) - 1;
   |
   = note: `bitwise_precedence` is `warn` by default
```

```jai fixed
#import "Basic";

low_bits :: (bits: int) -> int {
    return (1 << bits) - 1;
}

main :: () {
    print("%\n", low_bits(4));
}
```

Jai puts all the bitwise and shift operators one level above `*` and groups them left to right, so `1 << n - 1` means `(1 << n) - 1`.

### constant_condition

Finds an `if` or `while` whose condition the compiler shows is always true or false.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

check :: (count: s64) {
    if count > 10 {
        if count < 5 {
            print("never\n");
        }
    }
}

main :: () {
    check(20);
}
```

```diagnostic
warning[constant_condition]: this condition is always `false`
  --> example.jai:5:12
   |
 5 |         if count < 5 {
   |            ^^^^^^^^^
   |
   = help: the code it guards never runs: the values its operands can take here decide it; remove the test or fix the logic around it
   = note: `constant_condition` is `warn` by default
```

```jai fixed
#import "Basic";

check :: (count: s64) {
    if count > 10 {
        if count < 50 {
            print("between\n");
        }
    }
}

main :: () {
    check(20);
}
```

Reports the condition behind a branch that never runs, such as `if count < 5` inside `if count > 10`, or an `else` after a test that always holds. It reads the compiler's reachability facts (`jaic::sema::reachability` and `jaic::ide::values`, which also drive the editor's fading). A condition that depends on the target (`OS`, `CPU`, `ARCHITECTURE`, a size or alignment that differs between targets, or a constant built from them) isn't reported, and the code it guards isn't faded, because another target takes the other branch.

### defer_in_loop

Finds a `defer` in a loop body that cleans up something from outside the loop.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    buffer := alloc(64);
    names := string.["a", "b", "c"];

    for names {
        defer free(buffer);
        print("%\n", it);
    }
}
```

```diagnostic
warning[defer_in_loop]: this `defer` runs at the end of every iteration, not when the procedure returns
  --> example.jai:8:9
   |
 8 |         defer free(buffer);
   |         ^^^^^^^^^^^^^^^^^^
   |
   = help: move it before the loop if it should run once
   = note: `defer_in_loop` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    buffer := alloc(64);

    defer free(buffer);

    names := string.["a", "b", "c"];

    for names {
        print("%\n", it);
    }
}
```

A loop body's scope ends on every iteration, so `defer free(buffer)` inside it frees a buffer declared outside after the first pass.

### dropped_result

Finds a call drops the `bool` that follows the values it keeps (`n := to_integer(s);`).

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

parse :: (text: string) -> int, bool {
    if text == "7" return 7, true;
    return 0, false;
}

main :: () {
    value := parse("x");
    print("%\n", value);
}
```

```diagnostic
warning[dropped_result]: `parse` returns 2 values but this keeps 1; the next value is a `bool`, which usually says whether the call worked
  --> example.jai:9:14
   |
 9 |     value := parse("x");
   |              ^^^^^^^^^^
   |
help: receive the flag, or write `, _` to show it is ignored on purpose
   |
 9 ~     value, _ := parse("x");
   |
   = note: `dropped_result` is `warn` by default
```

```jai fixed
#import "Basic";

parse :: (text: string) -> int, bool {
    if text == "7" return 7, true;
    return 0, false;
}

main :: () {
    value, ok := parse("x");
    if !ok print("not a number\n");
    else print("%\n", value);
}
```

Reports a declaration or assignment from a call that returns more values than you name, where the first one dropped is a `bool`. `value := parse(text);` quietly turns a failed parse into `0`.

### duplicate_condition

Finds an `else if` that repeats an earlier condition.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

describe :: (key: int) {
    if key == 1 print("one\n");
    else if key == 2 print("two\n");
    else if key == 1 print("uno\n");
}

main :: () {
    describe(1);
}
```

```diagnostic
warning[duplicate_condition]: `key == 1` was already tested earlier in this chain
  --> example.jai:6:13
   |
 6 |     else if key == 1 print("uno\n");
   |             ^^^^^^^^
   |
help: this branch can never run: was another condition meant?
   |
 6 -     else if key == 1 print("uno\n");
   |
   = note: `duplicate_condition` is `warn` by default
```

```jai fixed
#import "Basic";

describe :: (key: int) {
    if key == 1 print("one\n");
    else if key == 2 print("two\n");
    else if key == 3 print("three\n");
}

main :: () {
    describe(1);
}
```

Reports an `else if` whose condition repeats an earlier one in the chain. The conditions have to be free of side effects, and a call in between starts the comparison over.

### erasing_op

Finds an operation that is always `0` (`x * 0`, `x & 0`).

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

offset :: (row: int, col: int) -> int {
    return row * 0 + col;
}

main :: () {
    print("%\n", offset(2, 3));
}
```

```diagnostic
warning[erasing_op]: `row * 0` is always `0`
  --> example.jai:4:12
   |
 4 |     return row * 0 + col;
   |            ^^^^^^^
   |
help: `*` with this literal erases `row`: was another value meant?
   |
 4 ~     return 0 + col;
   |
   = note: `erasing_op` is `warn` by default
```

```jai fixed
#import "Basic";

offset :: (row: int, col: int) -> int {
    return row * 8 + col;
}

main :: () {
    print("%\n", offset(2, 3));
}
```

Reports an integer operation that is zero whatever its other operand holds, such as `x * 0`, `x & 0` or `x % 1`. Inside an index or array literal it is left alone, where a `0 *` lines a row up with its neighbours.

### identical_branches

Finds an `if`/`else` or `ifx` whose branches are the same.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    n := 3;
    label := ifx n > 0 then "positive" else "positive";
    print("%\n", label);
}
```

```diagnostic
warning[identical_branches]: both branches of this `ifx` are the same
  --> example.jai:5:14
   |
 5 |     label := ifx n > 0 then "positive" else "positive";
   |              ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
help: the condition decides nothing: was one branch meant to differ?
   |
 5 ~     label := "positive";
   |
   = note: `identical_branches` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    n := 3;
    label := ifx n > 0 then "positive" else "not positive";
    print("%\n", label);
}
```

Reports branches that are the same, compared token by token. Empty branches, `#if` and the last link of an `else if` chain are left alone.

### identical_operands

Finds an operator with the same expression on both sides (`a == a`).

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

Vec :: struct {
    x: int;
    y: int;
}

same :: (a: Vec, b: Vec) -> bool {
    return a.x == b.x && a.y == a.y;
}

main :: () {
    print("%\n", same(.{ 1, 2 }, .{ 1, 3 }));
}
```

```diagnostic
warning[identical_operands]: both sides of `==` are `a.y`
  --> example.jai:9:26
   |
 9 |     return a.x == b.x && a.y == a.y;
   |                          ^^^^^^^^^^
   |
   = help: the result is always `true`; was one side meant to be something else?
   = note: `identical_operands` is `warn` by default
```

```jai fixed
#import "Basic";

Vec :: struct {
    x: int;
    y: int;
}

same :: (a: Vec, b: Vec) -> bool {
    return a.x == b.x && a.y == b.y;
}

main :: () {
    print("%\n", same(.{ 1, 2 }, .{ 1, 3 }));
}
```

Reports the same expression, with no calls in it, on both sides of a comparison, `-`, `/`, `%`, `&`, `|`, `^`, `&&` or `||`. Float `==`, `!=` and `-` are left alone, being NaN tests, and so are operator procedures.

### infinite_loop

Finds a `while` whose condition nothing in the loop changes.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

sum :: (values: [] int) -> int {
    total := 0;
    i := 0;

    while i < values.count {
        total += values[i];
    }

    return total;
}

main :: () {
    print("%\n", sum(.[1, 2, 3]));
}
```

```diagnostic
warning[infinite_loop]: this loop's condition never changes inside it
  --> example.jai:7:11
   |
 7 |     while i < values.count {
   |           ^^^^^^^^^^^^^^^^
   |
   = help: nothing in the loop assigns `i` or `values`, and it has no `break` or `return`: once entered it never ends
   = note: `infinite_loop` is `warn` by default
```

```jai fixed
#import "Basic";

sum :: (values: [] int) -> int {
    total := 0;
    i := 0;

    while i < values.count {
        total += values[i];
        i += 1;
    }

    return total;
}

main :: () {
    print("%\n", sum(.[1, 2, 3]));
}
```

Reports a loop whose condition reads only locals, parameters and literals that the body never changes. Loops whose body has `break`, `return`, `#insert`, `#asm`, `using`, a macro call or a taken address are skipped.

### integer_division_in_float

Finds an integer division whose result is used as a float.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    done := 3;
    total := 4;
    ratio := cast(float) (done / total);
    print("%\n", ratio);
}
```

```diagnostic
warning[integer_division_in_float]: integer division `done / total` is converted to a float: the remainder is lost first
  --> example.jai:6:27
   |
 6 |     ratio := cast(float) (done / total);
   |                           ^^^^^^^^^^^^
   |
help: divide as floats: `cast(float) done / total`
   |
 6 ~     ratio := cast(float) (cast(float) done / total);
   |
   = note: `integer_division_in_float` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    done := 3;
    total := 4;
    ratio := cast(float) done / cast(float) total;
    print("%\n", ratio);
}
```

The operands of a division are typed before the result is cast, so two integers divide as integers first and the fraction is already gone.

### leaked_temporary

Finds an inferred owned result that is only compared, measured, indexed or printed, so nothing can free it.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

is_seven :: (n: int) -> bool {
    return sprint("%", n) == "7";
}

main :: () {
    print("%\n", is_seven(7));
}
```

```diagnostic
warning[leaked_temporary]: the memory `sprint` allocates is only compared and never freed
  --> example.jai:4:12
   |
 4 |     return sprint("%", n) == "7";
   |            ^^^^^^^^^^^^^^
   |
   = help: keep it in a local and `defer free` it, or use a temporary-storage procedure such as `tprint`
   = note: `leaked_temporary` is `warn` by default
```

```jai fixed
#import "Basic";

is_seven :: (n: int) -> bool {
    return tprint("%", n) == "7";
}

main :: () {
    print("%\n", is_seven(7));
}
```

Reports a call of a procedure that allocates its result (`sprint`, `join`, `copy_string`, ...) where the result is read on the spot and dropped: an operand of a comparison, the receiver of `.count` or of an index, or a value argument of a `@PrintLike` call.

### modified_range_bound

Finds a variable bounding a `for` range assigned in the loop, which does not change it.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

count_nonzero :: (xs: [] int) -> int {
    n := xs.count;

    for 0..n - 1 {
        if xs[it] == 0 n -= 1;
    }

    return n;
}

main :: () {
    print("%\n", count_nonzero(.[1, 0, 2]));
}
```

```diagnostic
warning[modified_range_bound]: `n` bounds this loop's range, which was fixed before the first iteration: changing it here does not change the loop
  --> example.jai:7:24
   |
 7 |         if xs[it] == 0 n -= 1;
   |                        ^
   |
   = help: use a `while` loop if the bound should follow the change, or a separate variable if it should not
   = note: `modified_range_bound` is `warn` by default
```

```jai fixed
#import "Basic";

count_nonzero :: (xs: [] int) -> int {
    n := xs.count;

    for xs {
        if it == 0 n -= 1;
    }

    return n;
}

main :: () {
    print("%\n", count_nonzero(.[1, 0, 2]));
}
```

Reports a loop that changes the local named as the end of its own range, such as `n` in `0..n-1`, which was read once before the loop began. Bounds like `xs.count` are left alone.

### no_effect

Finds a statement that computes a value and drops it (`x == 5;`).

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    total := 1;
    total + 1;
    print("%\n", total);
}
```

```diagnostic
warning[no_effect]: this statement has no effect
  --> example.jai:5:5
   |
 5 |     total + 1;
   |     ^^^^^^^^^
   |
help: to update `total`, write `total += 1;`
   |
 5 ~     total += 1;
   |
   = note: `no_effect` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    total := 1;
    total += 1;
    print("%\n", total);
}
```

Reports an expression statement with no call in it. The editor offers what you probably meant: `==` becomes `=`, `x + 1;` becomes `x += 1;`, a procedure name gets `()`, and anything else is removed.

### note_ends_with_separator

Finds a note whose text ends with `,` or `;`, which was probably meant to end the list or statement.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

helper :: () {} @tag;

main :: () {
    helper();
    print("done\n");
}
```

```diagnostic
warning[note_ends_with_separator]: `;` is part of the note `@tag;`
  --> example.jai:3:17
   |
 3 | helper :: () {} @tag;
   |                 ^^^^^
   |
help: put a space before the `;` to end the note there
   |
 3 ~ helper :: () {} @tag ;
   |
   = note: `note_ends_with_separator` is `warn` by default
```

```jai fixed
#import "Basic";

helper :: () {} @tag ;

main :: () {
    helper();
    print("done\n");
}
```

Reports a plain note (not `@"..."`) whose text ends with `,` or `;`. The punctuation is part of the note, so it no longer ends the parameter list or statement, and the editor offers to put a space before it.

### pointer_into_resizable

Finds a pointer into a resizable array used after a `@GrowsArray` call may have moved the array (`p := *xs[i]; array_add(*xs, v); use(p);`).

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

Item :: struct {
    value: int;
}

main :: () {
    items: [..] Item;

    defer array_free(items);

    array_add(*items, .{ 1 });
    items.count = items.allocated;
    first := *items[0];

    array_add(*items, .{ 2 });

    print("%\n", first.value);
}
```

```diagnostic
warning[pointer_into_resizable]: `first` points into `items`, which `array_add` may have moved by now
  --> example.jai:18:18
   |
14 |     first := *items[0];
   |              --------- pointer derived here
   ...
16 |     array_add(*items, .{ 2 });
   |     ------------------------- `items` storage invalidated here
   ...
18 |     print("%\n", first.value);
   |                  ^^^^^ pointer used here after its storage was invalidated
   |
   = help: take the pointer again after the array has grown, or keep the index instead
   = note: `pointer_into_resizable` is `warn` by default
```

```jai fixed
#import "Basic";

Item :: struct {
    value: int;
}

main :: () {
    items: [..] Item;

    defer array_free(items);

    array_add(*items, .{ 1 });
    first := items[0];

    array_add(*items, .{ 2 });

    print("%\n", first.value);
}
```

A resizable array that outgrows its storage gets a new block and frees the old one, so a pointer taken into the old one dangles. This rule uses the [lifetime engine](../tools/jailint.md#lifetime-rules), and `pointer_lifetime` also covers removals and moves.

By default it reports growth that happens on every path, and strict mode also reports growth on one branch:

```jai
first := *names[0];
if verbose  array_add(*names, "grace");
print("%\n", first.*);   // strict: `first` may outlive the storage it refers to
```

See [Must and strict](../book/memory-safety.md#must-and-strict) for the full example and output.

### push_in_static_if

Finds a scoped push directly in an `#if` arm, which lasts past the arm.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

USE_ARENA :: true;

main :: () {
    arena := context.allocator;

    #if USE_ARENA {
        push_allocator(arena);
    }

    print("%\n", alloc(8) != null);
}
```

```diagnostic
warning[push_in_static_if]: this push lasts until the end of the enclosing procedure, not the end of the `#if` arm
  --> example.jai:9:9
   |
 9 |         push_allocator(arena);
   |         ^^^^^^^^^^^^^^^^^^^^^
   |
   = help: wrap it and the code it covers in a `{ }` block, or move it out of the `#if`
   = note: `push_in_static_if` is `warn` by default
```

`#if` adds no scope, so a `push_allocator(a);` directly in an `#if` or `#else` arm lasts to the end of the enclosing block or procedure rather than of the arm.

### self_assignment

Finds a value assigned to itself (`x = x;`).

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

Size :: struct {
    width: int;
    height: int;
}

set_width :: (size: *Size, width: int) {
    width = width;
}

main :: () {
    s: Size;
    set_width(*s, 4);
    print("%\n", s);
}
```

```diagnostic
warning[self_assignment]: `width` is assigned to itself
  --> example.jai:9:5
   |
 9 |     width = width;
   |     ^^^^^^^^^^^^^
   |
help: this does nothing; was another value or target meant? (after `using`, both sides name the same field)
   |
 9 -     width = width;
   |
   = note: `self_assignment` is `warn` by default
```

```jai fixed
#import "Basic";

Size :: struct {
    width: int;
    height: int;
}

set_width :: (size: *Size, width: int) {
    size.width = width;
}

main :: () {
    s: Size;
    set_width(*s, 4);
    print("%\n", s);
}
```

Reports `x = x;`. It isn't fixed automatically, because the mistake may be in the other side.

### shadowed_it

Finds a nested `for` hides an `it` the enclosing loop uses.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    rows := int.[1, 2];

    for rows {
        for 0..it print("%", it);
        print(" row %\n", it);
    }
}
```

```diagnostic
warning[shadowed_it]: this loop's `it` hides the `it` of the loop on line 6, which is also used
  --> example.jai:7:9
   |
 7 |         for 0..it print("%", it);
   |         ^^^^^^^^^
   |
   = help: name one of the iterators: `for name: ...`
   = note: `shadowed_it` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    rows := int.[1, 2];

    for row: rows {
        for 0..row print("%", it);
        print(" row %\n", row);
    }
}
```

Reports an unnamed `for` inside another where the inner loop uses its own `it` and the outer one reads its `it` again afterwards. Saving it with `row := it;` before the inner loop is the usual idiom and isn't reported. It also reports a range loop inside another loop that counts up from 0 in a named counter and reads `it_index`, which only repeats that counter.

### shift_overflow

Finds a shift by at least the bit width of its operand (`x << 40` with `x: s32`).

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

high_word :: (bits: u32) -> u32 {
    return bits << 32;
}

main :: () {
    print("%\n", high_word(1));
}
```

```diagnostic
warning[shift_overflow]: shifting a `u32` by 32 shifts out all 32 of its bits
  --> example.jai:4:12
   |
 4 |     return bits << 32;
   |            ^^^^^^^^^^
   |
   = help: the shift count must be below 32; widen the value first, `(cast(u64) x) << 32`, if more bits are needed
   = note: `shift_overflow` is `warn` by default
```

```jai fixed
#import "Basic";

high_word :: (bits: u64) -> u64 {
    return bits << 32;
}

main :: () {
    print("%\n", high_word(1));
}
```

Reports a shift by at least the width of the type. The result is `0` (`-1` for `>>` on a negative signed value) whatever the operand holds, and the compiler accepts it.

### unclosed_resource

Finds a local opened by an `@Opens` call (`file_open`, `append(*builder, ..)`) that nothing closes.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";
#import "File";

is_readable :: (path: string) -> bool {
    file, ok := file_open(path);
    if !ok return false;

    return true;
}

main :: () {
    print("%\n", is_readable("notes.txt"));
}
```

```diagnostic
warning[unclosed_resource]: `file` is opened by `file_open` but nothing closes it
  --> example.jai:5:17
   |
 5 |     file, ok := file_open(path);
   |                 ^^^^^^^^^^^^^^^
   |
   = help: close it when done, for example with a `defer` right after opening
   = note: `unclosed_resource` is `warn` by default
```

```jai fixed
#import "Basic";
#import "File";

is_readable :: (path: string) -> bool {
    file, ok := file_open(path);
    if !ok return false;
    defer file_close(*file);

    return true;
}

main :: () {
    print("%\n", is_readable("notes.txt"));
}
```

Reports a local that received something from an `@Opens` call and that nothing closes.

### unknown_allow

Finds a `jailint:` comment that does nothing: an unknown rule, or a block comment.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

// jailint: allow(float_equlity)
is_zero :: (x: float) -> bool {
    return x == 0.0;
}

main :: () {
    print("%\n", is_zero(0.0));
}
```

```diagnostic
warning[unknown_allow]: `float_equlity` is not a jailint rule, so this comment allows nothing
  --> example.jai:3:19
   |
 3 | // jailint: allow(float_equlity)
   |                   ^^^^^^^^^^^^^
   |
help: did you mean `float_equality`? (`--list` shows every rule)
   |
 3 ~ // jailint: allow(float_equality)
   |
   = note: `unknown_allow` is `warn` by default
```

```jai fixed
#import "Basic";

// jailint: allow(float_equality)
is_zero :: (x: float) -> bool {
    return x == 0.0;
}

main :: () {
    print("%\n", is_zero(0.0));
}
```

Reports a name in a comment's `allow(...)` or `allow-file(...)` that isn't a rule, a category or `all`, and a block comment holding a `jailint:` marker, which is not read.

### unpaired_lock

Finds a `@Locks` call with a path that returns or ends without a matching `@Unlocks`.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";
#import "Thread";

State :: struct {
    mutex: Mutex;
    count: int;
    closed: bool;
}

bump :: (state: *State) -> bool {
    lock(*state.mutex);
    if state.closed return false;

    state.count += 1;
    unlock(*state.mutex);

    return true;
}

main :: () {
    state: State;
    init(*state.mutex);
    print("%\n", bump(*state));
}
```

```diagnostic
warning[unpaired_lock]: this `return` leaves `*state.mutex` locked
  --> example.jai:12:21
   |
12 |     if state.closed return false;
   |                     ^^^^^^^^^^^^^
   |
   = help: unlock it before returning, or `defer` the unlock right after locking
   = note: `unpaired_lock` is `warn` by default
```

```jai fixed
#import "Basic";
#import "Thread";

State :: struct {
    mutex: Mutex;
    count: int;
    closed: bool;
}

bump :: (state: *State) -> bool {
    lock(*state.mutex);
    defer unlock(*state.mutex);

    if state.closed return false;

    state.count += 1;

    return true;
}

main :: () {
    state: State;
    init(*state.mutex);
    print("%\n", bump(*state));
}
```

Reports a `@Locks` call made as a statement with an argument (`lock(*state.mutex);`) at the top level of a procedure body, when some path reaches a `return` or the end of the body without an `@Unlocks` call on the same argument or a `defer` of one.

### unsigned_range_end_minus_one

Finds `for 0..n-1` with an unsigned `n`, which wraps around when `n` is 0.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";

sum :: (data: *u8, n: u32) -> int {
    total := 0;

    for i: 0..n - 1 {
        total += data[i];
    }

    return total;
}

main :: () {
    bytes := u8.[1, 2, 3];
    print("%\n", sum(bytes.data, 3));
}
```

```diagnostic
warning[unsigned_range_end_minus_one]: `n` is unsigned, so this range runs past the end when it is 0
  --> example.jai:6:15
   |
 6 |     for i: 0..n - 1 {
   |               ^^^^^
   |
   = help: `n` has type `u32` and `- 1` wraps around at 0: check for 0 first, or count with a signed integer
   = note: `unsigned_range_end_minus_one` is `warn` by default
```

```jai fixed
#import "Basic";

sum :: (data: *u8, n: s64) -> int {
    total := 0;

    for i: 0..n - 1 {
        total += data[i];
    }

    return total;
}

main :: () {
    bytes := u8.[1, 2, 3];
    print("%\n", sum(bytes.data, 3));
}
```

Ranges include their end, so `0..n-1` visits the `n` indices below `n`, but with an unsigned `n` of `0` the end wraps around (or stops the program, with overflow checks on) instead of giving an empty loop.

### unused_private_declaration

Finds a `#scope_file` declaration that nothing in its file uses.

Category `suspicious`, `warn` by default.

An editor fades the code it marks.

```jai example
#import "Basic";

main :: () {
    print("hello\n");
}

#scope_file

LIMIT :: 64;
```

```diagnostic
warning[unused_private_declaration]: `LIMIT` is private to this file and nothing in the file uses it
  --> example.jai:9:1
   |
 9 | LIMIT :: 64;
   | ^^^^^
   |
help: delete it, or put it under `#scope_export` if another file should use it
   |
 8 - 
 9 - LIMIT :: 64;
   |
   = note: `unused_private_declaration` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    print("hello\n");
}
```

Reports a procedure, struct, enum, constant or variable declared after `#scope_file` whose name appears nowhere else in the file. A mention in its own declaration doesn't count, so a procedure that only calls itself is unused, while mentions in code an `#if` left out do.

`--fix` deletes the declaration with the comments directly above it and one blank line, except one that runs code at compile time (`#run`, or a call in its value) or a variable whose initializer may have effects. The editor also offers to export it, putting `#scope_export` before it (in place of a `#scope_file` right above) and `#scope_file` after it, so that no other declaration changes scope, the latter omitted when the file ends there or another scope directive follows.

### unused_result

Finds a call to a `@UseResult` procedure, as a statement.

Category `suspicious`, `warn` by default.

```jai example
#import "Basic";
#import "String";

main :: () {
    line := "  hello  ";

    trim(line);

    print("[%]\n", line);
}
```

```diagnostic
warning[unused_result]: the result of `trim` is discarded; it does not change its arguments
  --> example.jai:7:5
   |
 7 |     trim(line);
   |     ^^^^^^^^^^
   |
help: to update the argument, write `line = trim(line);`
   |
 7 ~     line = trim(line);
   |
   = note: `unused_result` is `warn` by default
```

```jai fixed
#import "Basic";
#import "String";

main :: () {
    line := "  hello  ";

    line = trim(line);

    print("[%]\n", line);
}
```

Reports a discarded result of a procedure declared `@UseResult`, as many in `Basic`, `String` and `Math` are. Your own `trim` is left alone unless it carries the note. A call that passes a pointer may change what it points to, so it is left alone, unless the procedure is also noted `@Locks`, as `Io.lock` is.

### unused_suppression

Finds a name in a `// jailint: allow(...)` comment or `@jailint_allow` note that silences nothing.

Category `suspicious`, `warn` by default.

An editor fades the code it marks.

```jai example
#import "Basic";

scale :: (a: int) -> int {
    // jailint: allow(unused_variable)
    total := a * 2;

    return total;
}

main :: () {
    print("%\n", scale(4));
}
```

```diagnostic
warning[unused_suppression]: `unused_variable` allows nothing here
  --> example.jai:4:23
   |
 4 |     // jailint: allow(unused_variable)
   |                       ^^^^^^^^^^^^^^^
   |
help: nothing it covers is reported any more; remove it
   |
 4 -     // jailint: allow(unused_variable)
   |
   = note: `unused_suppression` is `warn` by default
```

```jai fixed
#import "Basic";

scale :: (a: int) -> int {
    total := a * 2;

    return total;
}

main :: () {
    print("%\n", scale(4));
}
```

Reports a name in a `// jailint: allow(...)`, `allow-file(...)` or `@jailint_allow(...)` that silenced nothing, on the name or on the whole note.

`--fix` takes the name out of a comment's list, or removes the whole comment when no other name or trailing words are left. It leaves `@jailint_allow` notes alone.

## Complexity

Code that says something in a roundabout way. Default: `warn`.

### bool_comparison

Finds comparing a bool with `true` or `false`.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    ready := true;

    if ready == true print("ready\n");
}
```

```diagnostic
warning[bool_comparison]: comparing a bool with `true`: `ready == true`
  --> example.jai:6:8
   |
 6 |     if ready == true print("ready\n");
   |        ^^^^^^^^^^^^^
   |
help: write `ready`
   |
 6 ~     if ready print("ready\n");
   |
   = note: `bool_comparison` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    ready := true;

    if ready print("ready\n");
}
```

Reports a comparison with `true` or `false` when the other side is a `bool` that isn't constant.

### identity_op

Finds an operation that changes nothing (`x + 0`, `x * 1`).

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

size_in_bytes :: (count: int) -> int {
    return count * 1;
}

main :: () {
    print("%\n", size_in_bytes(8));
}
```

```diagnostic
warning[identity_op]: `count * 1` is just `count`: `*` with this operand changes nothing
  --> example.jai:4:12
   |
 4 |     return count * 1;
   |            ^^^^^^^^^
   |
help: write `count`
   |
 4 ~     return count;
   |
   = note: `identity_op` is `warn` by default
```

```jai fixed
#import "Basic";

size_in_bytes :: (count: int) -> int {
    return count;
}

main :: () {
    print("%\n", size_in_bytes(8));
}
```

Reports an operation that changes nothing. Inside a larger expression, `0 + x`, operations in indexes and array literals and shifts by `0` are left alone, since they line up with their neighbours.

A statement that stores the unchanged value back (`x = x + 0;`, `x *= 1;`, `x <<= 0;`, `x &= ~0;`) is reported as a whole, and the fix removes it along with its line. The target has to be free of calls, so `a[next()] += 0;` is left alone. `x = x;` belongs to `self_assignment`, which has no fix.

### index_only_loop

Finds `for i: 0..xs.count-1` where `i` only indexes `xs`.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

sum :: (xs: [] int) -> int {
    total := 0;

    for i: 0..xs.count - 1 {
        total += xs[i];
    }

    return total;
}

main :: () {
    print("%\n", sum(.[1, 2, 3]));
}
```

```diagnostic
warning[index_only_loop]: `i` is only used to index `xs`
  --> example.jai:6:5
   |
 6 |     for i: 0..xs.count - 1 {
   |     ^^^^^^^^^^^^^^^^^^^^^^
   |
help: loop over the elements: `for xs` and `it`
   |
 6 ~     for xs {
 7 ~         total += it;
   |
   = note: `index_only_loop` is `warn` by default
```

```jai fixed
#import "Basic";

sum :: (xs: [] int) -> int {
    total := 0;

    for xs {
        total += it;
    }

    return total;
}

main :: () {
    print("%\n", sum(.[1, 2, 3]));
}
```

Reports a loop over `0..xs.count-1` that uses its index to reach the elements of `xs`. It becomes `for xs`, or `for *xs` when elements are written, with other uses of `i` becoming `it_index`. Loops that could change `xs` some other way are left alone: a call that may write memory the loop doesn't own, or a store through a pointer or to a global. `break i` and `continue i` keep `--fix` away.

### int_plus_one

Finds `x >= y + 1`, which is `x > y`.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

over_limit :: (count: int, limit: int) -> bool {
    return count >= limit + 1;
}

main :: () {
    print("%\n", over_limit(5, 4));
}
```

```diagnostic
warning[int_plus_one]: `count >= limit + 1` is a strict comparison written with `1`
  --> example.jai:4:12
   |
 4 |     return count >= limit + 1;
   |            ^^^^^^^^^^^^^^^^^^
   |
help: write `count > limit`
   |
 4 ~     return count > limit;
   |
   = note: `int_plus_one` is `warn` by default
```

```jai fixed
#import "Basic";

over_limit :: (count: int, limit: int) -> bool {
    return count > limit;
}

main :: () {
    print("%\n", over_limit(5, 4));
}
```

Reports `x >= y + 1` and its relatives, for integers and only the literal `1`. The editor offers the strict comparison, but `--fix` leaves it, because where `y + 1` wraps at the top of the type the two forms differ.

### loop_with_break_condition

Finds `while true { if !c break; ... }`, a loop whose condition is its first statement.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    i := 0;

    while true {
        if i >= 10 break;
        i += 1;
    }

    print("%\n", i);
}
```

```diagnostic
warning[loop_with_break_condition]: this loop leaves on its first statement; the test belongs in the `while`
  --> example.jai:6:11
   |
 6 |     while true {
   |           ^^^^
   |
help: write `while i < 10` and drop the `if`
   |
 6 -     while true {
 7 -         if i >= 10 break;
 6 +     while i < 10 {
   |
   = note: `loop_with_break_condition` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    i := 0;

    while i < 10 {
        i += 1;
    }

    print("%\n", i);
}
```

Reports a `while true` (not one in a macro) whose body starts with an `if`, without an `else`, that only does an unlabelled `break`, with or without braces. The condition belongs on the `while`.

### manual_array_find

Finds a loop that searches an array and breaks with a found flag or index, which `array_find` does.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

has :: (names: [] string, wanted: string) -> bool {
    found := false;

    for names {
        if it == wanted {
            found = true;
            break;
        }
    }

    return found;
}

main :: () {
    print("%\n", has(.["ada", "grace"], "grace"));
}
```

```diagnostic
warning[manual_array_find]: this loop looks for `wanted` in `names` by hand
  --> example.jai:6:5
   |
 6 |     for names {
   |     ^^^^^^^^^
   |
   = help: `array_find(names, wanted)` returns whether it was found, and the index after that
   = note: `manual_array_find` is `warn` by default
```

```jai fixed
#import "Basic";

has :: (names: [] string, wanted: string) -> bool {
    found := array_find(names, wanted);
    return found;
}

main :: () {
    print("%\n", has(.["ada", "grace"], "grace"));
}
```

Reports a `for` over an array whose body is a single `if` without an `else`, comparing the loop's value (`it` or its name) with another expression of the same type that doesn't mention the loop's names, and assigning `true`, `false`, the value or the index to variables outside the loop before a `break`. Loops over pointers, in reverse or with a custom iterator are left alone, as are searches that compare a member (`it.id == key`), which need a comparison procedure. There is no fix.

### manual_assign_op

Finds `a = a + b` instead of `a += b`.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    total := 10;
    price := 5;

    total = total + price;

    print("%\n", total);
}
```

```diagnostic
warning[manual_assign_op]: `total` is updated with `+` spelled out
  --> example.jai:7:5
   |
 7 |     total = total + price;
   |     ^^^^^^^^^^^^^^^^^^^^^
   |
help: write `total += price`
   |
 7 ~     total += price;
   |
   = note: `manual_assign_op` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    total := 10;
    price := 5;

    total += price;

    print("%\n", total);
}
```

Reports `x = x + y` where `x += y` says the same. The target has to be free of side effects and the operation has to keep its type.

### manual_clamp

Finds a value kept between two constant bounds by hand instead of with `clamp`.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    volume := 140;
    volume = max(0, min(100, volume));
    print("%\n", volume);
}
```

```diagnostic
warning[manual_clamp]: `volume` is kept between `0` and `100` by hand
  --> example.jai:5:14
   |
 5 |     volume = max(0, min(100, volume));
   |              ^^^^^^^^^^^^^^^^^^^^^^^^
   |
help: write `clamp(volume, 0, 100)`
   |
 5 ~     volume = clamp(volume, 0, 100);
   |
   = note: `manual_clamp` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    volume := 140;
    volume = clamp(volume, 0, 100);
    print("%\n", volume);
}
```

Reports a clamp written out by hand, for numbers with constant bounds where the lower isn't above the upper (a swapped pair is for `min_max`).

### manual_index_counter

Finds a counter incremented in a `for` loop that always equals `it_index`.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

show :: (names: [] string) {
    n := 0;

    for names {
        print("% %\n", n, it);
        n += 1;
    }
}

main :: () {
    show(.["ada", "grace"]);
}
```

```diagnostic
warning[manual_index_counter]: `n` always equals `it_index` of the loop that follows
  --> example.jai:4:5
   |
 4 |     n := 0;
   |     ^
   |
help: use `it_index` instead of counting by hand
   |
 4 -     n := 0;
 7 -         print("% %\n", n, it);
 8 -         n += 1;
 6 +         print("% %\n", it_index, it);
   |
   = note: `manual_index_counter` is `warn` by default
```

```jai fixed
#import "Basic";

show :: (names: [] string) {
    for names {
        print("% %\n", it_index, it);
    }
}

main :: () {
    show(.["ada", "grace"]);
}
```

Reports `n := 0` right before a forward `for` (in a block, a `case` body or an `#if` branch) with `n += 1` at the end of the body (or `defer n += 1`), where `n` isn't used after the loop, since `it_index` already counts. Loops that use the counter in a `defer` or where the index's name means something else, and loops with an `#insert`, aren't reported.

### needless_bool

Finds `ifx c then true else false` and `if c return true; else return false;`.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

is_positive :: (n: int) -> bool {
    if n > 0 return true;
    else return false;
}

main :: () {
    print("%\n", is_positive(3));
}
```

```diagnostic
warning[needless_bool]: this `if` returns its own condition as a `bool`
  --> example.jai:4:5
   |
 4 |     if n > 0 return true;
   |     ^^^^^^^^^^^^^^^^^^^^^
   |
help: write `return n > 0;`
   |
 4 -     if n > 0 return true;
 5 -     else return false;
 4 +     return n > 0;
   |
   = note: `needless_bool` is `warn` by default
```

```jai fixed
#import "Basic";

is_positive :: (n: int) -> bool {
    return n > 0;
}

main :: () {
    print("%\n", is_positive(3));
}
```

Reports `ifx c then true else false` and `if` statements that only return or assign `true` and `false`, such as `if c return true; return false;`, where the condition itself will do. The trailing form is left alone when an earlier guard in the block also returns a literal.

### redundant_alias

Finds a local that only exists to be copied into another local or returned.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

square :: (n: int) -> int {
    result := n * n;
    return result;
}

main :: () {
    print("%\n", square(4));
}
```

```diagnostic
warning[redundant_alias]: `result` is returned right after it is declared
  --> example.jai:4:5
   |
 4 |     result := n * n;
   |     ^^^^^^
   |
help: return the value directly
   |
 4 -     result := n * n;
 5 -     return result;
 4 +     return n * n;
   |
   = note: `redundant_alias` is `warn` by default
```

```jai fixed
#import "Basic";

square :: (n: int) -> int {
    return n * n;
}

main :: () {
    print("%\n", square(4));
}
```

A narrow style rule, so the fix never changes behaviour. All of these must hold:

- The two statements are adjacent with nothing (not even a comment) between them.
- The first name appears exactly twice in the body.
- The types are identical.
- No `#insert`, `using`, notes or flags are involved.

### redundant_cast

Finds a cast to the type the value already has.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    x: s32 = 5;
    y := cast(s32) x;
    print("%\n", y);
}
```

```diagnostic
warning[redundant_cast]: `x` is already `s32`
  --> example.jai:5:10
   |
 5 |     y := cast(s32) x;
   |          ^^^^^^^^^^^
   |
help: remove the cast
   |
 5 ~     y := x;
   |
   = note: `redundant_cast` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    x: s32 = 5;
    y := x;
    print("%\n", y);
}
```

Reports a cast to the type the value already has. Aliases such as `c_long` differ between platforms, so the value has to be declared with the same spelling of the type.

### redundant_deref

Finds `p.*.field` where `p.field` means the same.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

Point :: struct {
    x: int;
    y: int;
}

main :: () {
    p := Point.{ 1, 2 };
    q := *p;

    print("%\n", q.*.x + q.y);
}
```

```diagnostic
warning[redundant_deref]: `q.*` is not needed to reach `x`
  --> example.jai:12:19
   |
12 |     print("%\n", q.*.x + q.y);
   |                   ^^
   |
help: write `q.x`: member access already looks through the pointer
   |
12 ~     print("%\n", q.x + q.y);
   |
   = note: `redundant_deref` is `warn` by default
```

```jai fixed
#import "Basic";

Point :: struct {
    x: int;
    y: int;
}

main :: () {
    p := Point.{ 1, 2 };
    q := *p;

    print("%\n", q.x + q.y);
}
```

Reports `p.*.member` where `p` points to a struct or union, since `p.member` does the same.

### unnecessary_force_cast

Finds `cast,force` where the value already has the type or the conversion widens.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

widen :: (a: s32) -> s64 {
    return cast,force(s64) a;
}

main :: () {
    print("%\n", widen(7));
}
```

```diagnostic
warning[unnecessary_force_cast]: `cast,force` from `s32` to `s64` reinterprets nothing and has no range to check
  --> example.jai:4:12
   |
 4 |     return cast,force(s64) a;
   |            ^^^^^^^^^^^^^^
   |
help: remove `,force`: the plain cast does the same
   |
 4 ~     return cast(s64) a;
   |
   = note: `unnecessary_force_cast` is `warn` by default
```

```jai fixed
#import "Basic";

widen :: (a: s32) -> s64 {
    return cast(s64) a;
}

main :: () {
    print("%\n", widen(7));
}
```

`,force` reinterprets the bits of a number as a float (or back), or of one aggregate as another of the same size, and skips the range check of a narrowing integer cast. This reports it where a plain cast would do.

### useless_format

Finds `tprint("%", s)` or `sprint("%", s)` with a string `s`, which only copies it.

Category `complexity`, `warn` by default.

```jai example
#import "Basic";

greeting :: (name: string) -> string {
    return tprint("%", name);
}

main :: () {
    print("%\n", greeting("Ada"));
}
```

```diagnostic
warning[useless_format]: `tprint("%", name)` only copies a string
  --> example.jai:4:12
   |
 4 |     return tprint("%", name);
   |            ^^^^^^^^^^^^^^^^^
   |
help: use the string itself, or `copy_string` for a copy you own
   |
 4 ~     return name;
   |
   = note: `useless_format` is `warn` by default
```

```jai fixed
#import "Basic";

greeting :: (name: string) -> string {
    return name;
}

main :: () {
    print("%\n", greeting("Ada"));
}
```

Reports a call of a procedure noted `@FormatsToString` (the library's `tprint` and `sprint`) whose format is exactly `"%"` and whose only value is already a `string`.

## Style

Code that works but is not written the usual way. Default: `warn`.

### approx_constant

Finds a hand-typed `3.14159` or `1.4142` where `Math` has the constant.

Category `style`, `warn` by default.

```jai example
#import "Basic";

area :: (r: float) -> float {
    return 3.14159 * r * r;
}

main :: () {
    print("%\n", area(2));
}
```

```diagnostic
warning[approx_constant]: `3.14159` is an approximation of `PI`
  --> example.jai:4:12
   |
 4 |     return 3.14159 * r * r;
   |            ^^^^^^^
   |
help: write `PI` from `Math` (`PI64` for `float64`)
   |
 4 ~     return PI * r * r;
   |
   = note: `approx_constant` is `warn` by default
```

```jai fixed
#import "Basic";
#import "Math";

area :: (r: float) -> float {
    return PI * r * r;
}

main :: () {
    print("%\n", area(2));
}
```

Reports a literal that approximates a named constant. It needs at least four significant digits, since `3.14` is a rough value on purpose, and the digits have to match the constant up to where the literal stops, whether it was rounded or cut off.

### assert_constant

Finds `assert(true)` or `#assert true`, which can never fail.

Category `style`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    x := 3;

    assert(true, "x is positive");

    print("%\n", x);
}
```

```diagnostic
warning[assert_constant]: `assert(true)` can never fail
  --> example.jai:6:5
   |
 6 |     assert(true, "x is positive");
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
help: remove it, or assert the condition it stands in for
   |
 6 -     assert(true, "x is positive");
 7 - 
   |
   = note: `assert_constant` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    x := 3;

    assert(x > 0, "x is positive");

    print("%\n", x);
}
```

Reports `assert(true)`, which can never fail, so it's left over from a placeholder or a replaced condition. Only the literal `true` counts, and `assert(false, "unreachable")`, how a program says a path mustn't be reached, is never reported. The call has to be to a procedure noted `@AssertsArgument`, such as the library's `assert`.

### banner_comment

Finds a comment that is only a line of `-`, `=` or `*` fencing off a section.

Category `style`, `warn` by default.

```jai example
#import "Basic";

// -----------------------------------------------------------------------------
// Helpers

double :: (n: int) -> int {
    return n * 2;
}

main :: () {
    print("%\n", double(4));
}
```

```diagnostic
warning[banner_comment]: this comment is only a line of rule characters
  --> example.jai:3:1
   |
 3 | // -----------------------------------------------------------------------------
   | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
help: drop the line, and name the section in one plain `//` line if it needs a name; a long section can move to its own file
   |
 3 - // -----------------------------------------------------------------------------
   |
   = note: `banner_comment` is `warn` by default
```

```jai fixed
#import "Basic";

// Helpers

double :: (n: int) -> int {
    return n * 2;
}

main :: () {
    print("%\n", double(4));
}
```

Reports a comment, line or block, that is nothing but three or more of `-=*#~_`, such as `// ------`.

### broken_doc_link

Finds a link in a doc comment (`[name]`) that names no declaration.

Category `style`, `warn` by default.

```jai example
#import "Basic";

Point :: struct {
    x: int;
    y: int;
}

// Scales a [Point] and prints it with [prnt].
scale :: (p: Point) {
    print("%\n", p.x * 2);
}

main :: () {
    scale(.{ 1, 2 });
}
```

```diagnostic
warning[broken_doc_link]: `[prnt]` doesn't resolve to a declaration
  --> example.jai:8:40
   |
 8 | // Scales a [Point] and prints it with [prnt].
   |                                        ^^^^^^ not found from the documented declaration's scope
   |
help: did you mean `print`?
   |
 8 ~ // Scales a [Point] and prints it with [print].
   |
   = note: `broken_doc_link` is `warn` by default
```

```jai fixed
#import "Basic";

Point :: struct {
    x: int;
    y: int;
}

// Scales a [Point] and prints it with [print].
scale :: (p: Point) {
    print("%\n", p.x * 2);
}

main :: () {
    scale(.{ 1, 2 });
}
```

Only comments directly above a declaration (or trailing a field or parameter) are read. Links resolve like the language server's. Generated files are skipped, since the comments a bindings generator copies from a C header use brackets for other things.

A name declared only in another target's `#if` branch is in no scope of this compile. A link the compile cannot resolve is therefore also looked up in the module's declarations on every target. Those are read by parsing the files its entry reaches in both branches of each `#if` (`jaic::module_files::declarations`, the same files `jacket doc` reads, including those of the `internal/` modules that a facade module such as `Windows` re-exports):

- `[name]` and `[name.member]` resolve when the documented file's module declares `name` where that file can see it.
- `[Module.name]` resolves when that module exports `name`.
- Members of such a declaration are not checked.

A bare `[name]` is also accepted when a module the documented file imports exports `name` (`module_files::publishing_modules`, as the doc site resolves it).

### context_spelling

Finds `Context` where `#Context` names the context's type.

Category `style`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    current: Context;
    print("%\n", size_of(#Context) > 0);
}
```

```diagnostic
warning[context_spelling]: `Context` is the older spelling of `#Context`
  --> example.jai:4:14
   |
 4 |     current: Context;
   |              ^^^^^^^
   |
help: write `#Context`
   |
 4 ~     current: #Context;
   |
   = note: `context_spelling` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    current: #Context;
    print("%\n", size_of(#Context) > 0);
}
```

Only reports a `Context` that no declaration provides, so one your program declares or imports is left alone.

### enum_member_prefix

Finds every member of an enum starts with the enum's name.

Category `style`, `warn` by default.

```jai example
#import "Basic";

Color :: enum {
    COLOR_RED;
    COLOR_GREEN;
    COLOR_BLUE;
}

main :: () {
    print("%\n", Color.COLOR_GREEN);
}
```

```diagnostic
warning[enum_member_prefix]: every member of `Color` starts with `Color`
  --> example.jai:3:1
   |
 3 | Color :: enum {
   | ^^^^^
   |
   = help: members are used as `Color.NAME`, so the prefix repeats the enum's name: drop it
   = note: `enum_member_prefix` is `warn` by default
```

```jai fixed
#import "Basic";

Color :: enum {
    RED;
    GREEN;
    BLUE;
}

main :: () {
    print("%\n", Color.GREEN);
}
```

Reports an enum with two or more members that all begin with its name, ignoring case and `_` (`Token_Kind` and `TOKEN_KIND_IDENT`), and each have something left after it.

### mixed_case_hex_literals

Finds a hex literal with both upper and lower case digits (`0xDeadbeef`).

Category `style`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    mask := 0xFFfF;
    print("%\n", mask);
}
```

```diagnostic
warning[mixed_case_hex_literals]: `0xFFfF` mixes upper and lower case digits
  --> example.jai:4:13
   |
 4 |     mask := 0xFFfF;
   |             ^^^^^^
   |
help: write `0xFFFF`
   |
 4 ~     mask := 0xFFFF;
   |
   = note: `mixed_case_hex_literals` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    mask := 0xFFFF;
    print("%\n", mask);
}
```

Reports a hexadecimal literal that mixes upper and lower case. It reads tokens, so it needs no types, and literals in macros and generated files are skipped.

### needless_continue

Finds a `continue` as the last thing a loop body does.

Category `style`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    items := int.[1, 2, 3, 4];
    total := 0;

    for items {
        total += it;
        continue;
    }

    print("%\n", total);
}
```

```diagnostic
warning[needless_continue]: this `continue` is the last thing the loop does
  --> example.jai:9:9
   |
 9 |         continue;
   |         ^^^^^^^^^
   |
help: remove it
   |
 9 -         continue;
   |
   = note: `needless_continue` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    items := int.[1, 2, 3, 4];
    total := 0;

    for items {
        total += it;
    }

    print("%\n", total);
}
```

Reports an unlabelled `continue` at the end of a `for` or `while` body, or at the end of a branch of an `if` that is the body's last statement.

### neg_multiply

Finds `x * -1`, which is `-x`.

Category `style`, `warn` by default.

```jai example
#import "Basic";

flip :: (x: int) -> int {
    return x * -1;
}

main :: () {
    print("%\n", flip(5));
}
```

```diagnostic
warning[neg_multiply]: `x * -1` is a negation
  --> example.jai:4:12
   |
 4 |     return x * -1;
   |            ^^^^^^
   |
help: write `-x`
   |
 4 ~     return -x;
   |
   = note: `neg_multiply` is `warn` by default
```

```jai fixed
#import "Basic";

flip :: (x: int) -> int {
    return -x;
}

main :: () {
    print("%\n", flip(5));
}
```

Reports multiplying by `-1` to negate, for signed integers and floats and only the literals `-1` and `-1.0`.

### single_case_switch

Finds a `switch` with a single case, which is an `if`.

Category `style`, `warn` by default.

```jai example
#import "Basic";

Mode :: enum {
    QUIET;
    VERBOSE;
    DEBUG;
}

announce :: (mode: Mode) {
    if mode == {
        case .VERBOSE;
            print("loud\n");
    }
}

main :: () {
    announce(.VERBOSE);
}
```

```diagnostic
warning[single_case_switch]: this `switch` has a single case
  --> example.jai:10:5
   |
10 |     if mode == {
   |     ^^^^^^^^^^^^
   |
help: write an `if` instead
   |
10 -     if mode == {
11 -         case .VERBOSE;
12 -             print("loud\n");
10 +     if mode == .VERBOSE {
11 +         print("loud\n");
   |
   = note: `single_case_switch` is `warn` by default
```

```jai fixed
#import "Basic";

Mode :: enum {
    QUIET;
    VERBOSE;
    DEBUG;
}

announce :: (mode: Mode) {
    if mode == .VERBOSE print("loud\n");
}

main :: () {
    announce(.VERBOSE);
}
```

Reports a switch with one case of one value and at most a default, which reads better as an `if`.

### unnecessary_semicolon

Finds a `;` that ends nothing (`x = 1;;`, `if c { ... };`).

Category `style`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    total := 0;;
    total += 1;
    print("%\n", total);
}
```

```diagnostic
warning[unnecessary_semicolon]: this `;` ends nothing
  --> example.jai:4:16
   |
 4 |     total := 0;;
   |                ^
   |
help: remove it
   |
 4 ~     total := 0;
   |
   = note: `unnecessary_semicolon` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    total := 0;
    total += 1;
    print("%\n", total);
}
```

Reports an empty statement in a block, a `case`, a procedure body or at the top level of a file.

### unused_import

Finds an `#import` nothing in its scope uses.

Category `style`, `warn` by default.

An editor fades the code it marks.

```jai example
#import "Basic";
#import "Math";

main :: () {
    print("hello\n");
}
```

```diagnostic
warning[unused_import]: unused import "Math"
  --> example.jai:2:1
   |
 2 | #import "Math";
   | ^^^^^^^^^^^^^^
   |
help: remove it
   |
 2 - #import "Math";
   |
   = note: `unused_import` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    print("hello\n");
}
```

Reports an import nothing went through. An unnamed one counts as used if any lookup went through it, or, to be safe with unchecked code, if your files mention a name it exports. An unnamed import of a module with `#add_context` or a top-level `#run` is never reported: importing it has an effect.

### unused_parameter

Finds a parameter the procedure never uses.

Category `style`, `warn` by default.

An editor fades the code it marks.

```jai example
#import "Basic";

area_of :: (value: int, factor: int, label: string) -> int {
    return value * factor;
}

main :: () {
    print("%\n", area_of(2, 3, "six"));
}
```

```diagnostic
warning[unused_parameter]: unused parameter `label`
  --> example.jai:3:38
   |
 3 | area_of :: (value: int, factor: int, label: string) -> int {
   |                                      ^^^^^
   |
help: start its name with `_` if the signature must stay, or remove it
   |
 3 ~ area_of :: (value: int, factor: int, _label: string) -> int {
   |
   = note: `unused_parameter` is `warn` by default
```

```jai fixed
#import "Basic";

area_of :: (value: int, factor: int) -> int {
    return value * factor;
}

main :: () {
    print("%\n", area_of(2, 3));
}
```

`jaic` reports this too, from what its own compile recorded, and `jailint` runs the same check. It only looks at procedures whose every caller is in view: named, only ever called (never taken as a value), called at least once, not overloaded or exported, and without `#c_call`, `#foreign`, `#expand` or notes.

### unused_variable

Finds a local variable that is never used.

Category `style`, `warn` by default.

An editor fades the code it marks.

```jai example
#import "Basic";

main :: () {
    leftover := 5;
    print("hello\n");
}
```

```diagnostic
warning[unused_variable]: unused variable `leftover`
  --> example.jai:4:5
   |
 4 |     leftover := 5;
   |     ^^^^^^^^
   |
help: remove it
   |
 4 -     leftover := 5;
   |
   = note: `unused_variable` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    print("hello\n");
}
```

`jaic` reports this too, from what its own compile recorded, and `jailint` runs the same check. A name that appears anywhere else in its block is never reported, which covers code excluded by `#if` and `#asm`.

### zero_ptr

Finds `cast(*T) 0`, which is `null`.

Category `style`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    p := cast(*u8) 0;
    print("%\n", p);
}
```

```diagnostic
warning[zero_ptr]: `cast(*u8) 0` is a null pointer
  --> example.jai:4:10
   |
 4 |     p := cast(*u8) 0;
   |          ^^^^^^^^^^^
   |
help: write `null`
   |
 4 ~     p := null;
   |
   = note: `zero_ptr` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    p: *u8 = null;
    print("%\n", p);
}
```

Reports `cast(*T) 0` (or `0x0`) without cast modifiers, where `null` says it.

## Perf

Code that could be faster. Default: `warn`.

### format_push_string

Finds `append(*b, tprint(...))`, which formats into a new string to add it to a builder.

Category `perf`, `warn` by default.

```jai example
#import "Basic";

describe :: (name: string, value: int) -> string {
    builder: String_Builder;
    defer free_buffers(*builder);

    append(*builder, tprint("%: %\n", name, value));

    return builder_to_string(*builder);
}

main :: () {
    print("%\n", describe("x", 1));
}
```

```diagnostic
warning[format_push_string]: `tprint` formats into a new string just to append it to a builder
  --> example.jai:7:5
   |
 7 |     append(*builder, tprint("%: %\n", name, value));
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
help: `print_to_builder` writes into the builder directly
   |
 7 ~     print_to_builder(*builder, "%: %\n", name, value);
   |
   = note: `format_push_string` is `warn` by default
```

```jai fixed
#import "Basic";

describe :: (name: string, value: int) -> string {
    builder: String_Builder;
    defer free_buffers(*builder);

    print_to_builder(*builder, "%: %\n", name, value);

    return builder_to_string(*builder);
}

main :: () {
    print("%\n", describe("x", 1));
}
```

Reports a call of a procedure noted `@AppendsString` (the library's `append` of a string) whose string is itself a call of one noted `@FormatsToString` (`tprint`, `sprint`).

### manual_memcpy

Finds `for i: 0..n-1 { dst[i] = src[i]; }`, an element-by-element copy `memcpy` does at once.

Category `perf`, `warn` by default.

```jai example
#import "Basic";

copy_all :: (dst: *int, src: [] int, count: int) {
    for i: 0..count - 1 {
        dst[i] = src[i];
    }
}

main :: () {
    values := int.[1, 2, 3, 4];
    out: [4] int;

    copy_all(out.data, values, 4);
    print("%\n", out);
}
```

```diagnostic
warning[manual_memcpy]: this loop copies `src` into `dst` one element at a time
  --> example.jai:4:5
   |
 4 |     for i: 0..count - 1 {
   |     ^^^^^^^^^^^^^^^^^^^^
   |
   = help: copy the elements at once: `memcpy(dst, src.data, count * size_of(s64))`
   = note: `manual_memcpy` is `warn` by default
```

```jai fixed
#import "Basic";

copy_all :: (dst: *int, src: [] int, count: int) {
    memcpy(dst, src.data, count * size_of(int));
}

main :: () {
    values := int.[1, 2, 3, 4];
    out: [4] int;

    copy_all(out.data, values, 4);
    print("%\n", out);
}
```

Reports a `for` over a range from `0` whose only statement is `dst[i] = src[i];`, where `dst` and `src` are different names or member paths, both arrays or pointers, with the same element type.

### useless_resizable

Finds a local `[..] T` that is only filled with a known number of `array_add` calls and never resized.

Category `perf`, `warn` by default.

```jai example
#import "Basic";

main :: () {
    parts: [..] string;

    defer array_free(parts);

    array_add(*parts, "a");
    array_add(*parts, "b");

    for parts print("%\n", it);
}
```

```diagnostic
warning[useless_resizable]: `parts` is a resizable array that only ever holds 2 elements
  --> example.jai:4:5
   |
 4 |     parts: [..] string;
   |     ^^^^^
   |
   = help: a fixed array does not allocate: `parts: [2] string;`, and the call that frees it goes away
   = note: `useless_resizable` is `warn` by default
```

```jai fixed
#import "Basic";

main :: () {
    parts := string.["a", "b"];

    for parts print("%\n", it);
}
```

A resizable array allocates and has to be freed, while a handful of elements known up front fit in a fixed array on the stack (`parts: [2] string`).

## Pedantic

Stricter checks with more false positives. Default: `allow`.

### bool_to_int_with_if

Finds `ifx c then 1 else 0`, a `bool` turned into an integer with a branch.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

main :: () {
    ready := true;
    count := ifx ready then 1 else 0;
    print("%\n", count);
}
```

```diagnostic
warning[bool_to_int_with_if]: a `bool` is turned into an integer with a branch
  --> example.jai:5:14
   |
 5 |     count := ifx ready then 1 else 0;
   |              ^^^^^^^^^^^^^^^^^^^^^^^
   |
help: write `cast(s64) ready`
   |
 5 ~     count := cast(s64) ready;
   |
```

```jai fixed
#import "Basic";

main :: () {
    ready := true;
    count := cast(int) ready;
    print("%\n", count);
}
```

Off by default, since many find the `ifx` easier to read than the cast.

### cognitive_complexity

Finds a procedure whose branching scores above `max-complexity` (default 25).

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

Shown with these settings:

```toml
[lint]
max-complexity = 4
```

```jai example
#import "Basic";

sum_above :: (items: [] int, limit: int) -> int {
    total := 0;

    for items {
        if it < 0 continue;

        if it > limit {
            total += it;
        }
    }

    return total;
}

main :: () {
    print("%\n", sum_above(.[3, -1, 8], 2));
}
```

```diagnostic
warning[cognitive_complexity]: `sum_above` has a cognitive complexity of 5, past the limit of 4
  --> example.jai:3:1
   |
 3 | sum_above :: (items: [] int, limit: int) -> int {
   | ^^^^^^^^^
   |
   = help: split it into smaller procedures, return early, or name parts of long conditions
```

```jai fixed
#import "Basic";

sum_above :: (items: [] int, limit: int) -> int {
    total := 0;

    for items {
        if it > limit && it >= 0 total += it;
    }

    return total;
}

main :: () {
    print("%\n", sum_above(.[3, -1, 8], 2));
}
```

Scores how hard a procedure is to follow and reports the ones over `max-complexity`. Off by default.

### detached_doc_comment

Finds a comment that reads as a declaration's docs but has a blank line between it and the declaration.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

// Adds one to the number it is given.

bump :: (n: int) -> int {
    return n + 1;
}

main :: () {
    print("%\n", bump(1));
}
```

```diagnostic
warning[detached_doc_comment]: this comment is separated from `bump` by a blank line, so it is not its doc comment
  --> example.jai:3:1
   |
 3 | // Adds one to the number it is given.
   | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
help: remove the blank line to document it
   |
 4 - 
   |
```

```jai fixed
#import "Basic";

// Adds one to the number it is given.
bump :: (n: int) -> int {
    return n + 1;
}

main :: () {
    print("%\n", bump(1));
}
```

Reports a top-level procedure, struct or enum with a blank line between it and a comment above that reads as a sentence, meaning at least three words, starting with a capital or a backtick and ending in `.`, `!` or `?`. Section headings, commented-out code, `jailint:` directives and `TODO` markers aren't sentences, and a comment at the very top of a file is its header. The editor offers to close the gap, while `--fix` leaves it, since the comment may belong to the section below.

### excessive_nesting

Finds blocks nested deeper than `max-nesting` (default 6).

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

count_sums :: (a: [] int, b: [] int, c: [] int, target: int) -> int {
    hits := 0;

    for x: a {
        if x > 0 {
            for y: b {
                if y > 0 {
                    for z: c {
                        if z > 0 {
                            if x + y + z == target {
                                hits += 1;
                            }
                        }
                    }
                }
            }
        }
    }

    return hits;
}

main :: () {
    print("%\n", count_sums(.[1, 2], .[3, 4], .[5, 6], 9));
}
```

```diagnostic
warning[excessive_nesting]: this block is nested 7 deep, past the limit of 6
  --> example.jai:12:52
   |
12 |                             if x + y + z == target {
   |                                                    ^
   |
   = help: return or `continue` early, or move the inner part into its own procedure
```

```jai fixed
#import "Basic";

count_sums :: (a: [] int, b: [] int, c: [] int, target: int) -> int {
    hits := 0;

    for x: a {
        if x <= 0 continue;

        for y: b {
            if y <= 0 continue;

            for z: c {
                if z <= 0 continue;
                if x + y + z == target hits += 1;
            }
        }
    }

    return hits;
}

main :: () {
    print("%\n", count_sums(.[1, 2], .[3, 4], .[5, 6], 9));
}
```

Reports blocks nested deeper than `max-nesting`, where a level is a braced block or a `switch`, and `else if` chains and `#if` add none. Off by default.

### field_reassign_with_default

Finds `x: T; x.a = 1; x.b = 2;` where a struct literal `x := T.{ a = 1, b = 2 }` sets the fields at the declaration.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

Config :: struct {
    width: int = 80;
    height: int = 24;
    title: string;
}

make :: (title: string) -> Config {
    config: Config;
    config.width = 100;
    config.title = title;

    return config;
}

main :: () {
    print("%\n", make("demo"));
}
```

```diagnostic
warning[field_reassign_with_default]: `config` is made with its defaults and then its fields set
  --> example.jai:10:5
   |
10 |     config: Config;
   |     ^^^^^^
   |
help: set the fields in a struct literal where the variable is declared
   |
10 -     config: Config;
11 -     config.width = 100;
12 -     config.title = title;
10 +     config := Config.{ width = 100, title = title };
   |
```

```jai fixed
#import "Basic";

Config :: struct {
    width: int = 80;
    height: int = 24;
    title: string;
}

make :: (title: string) -> Config {
    return .{ width = 100, title = title };
}

main :: () {
    print("%\n", make("demo"));
}
```

Reports a struct declared with no value (`p: Point;`) whose fields are assigned right after. Naming them in the literal sets them where the variable is created, the other fields keeping the declaration's defaults, so a later edit can't separate the two.

### float_equality

Finds `==` or `!=` between two computed floats.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

same_total :: (a: float, b: float, expected: float) -> bool {
    return a + b == expected;
}

main :: () {
    print("%\n", same_total(0.1, 0.2, 0.3));
}
```

```diagnostic
warning[float_equality]: comparing floats for exact equality
  --> example.jai:4:12
   |
 4 |     return a + b == expected;
   |            ^^^^^^^^^^^^^^^^^
   |
   = help: compare the difference with a tolerance: `abs(a - b) < epsilon`
```

```jai fixed
#import "Basic";
#import "Math";

same_total :: (a: float, b: float, expected: float) -> bool {
    return abs(a + b - expected) < 0.000001;
}

main :: () {
    print("%\n", same_total(0.1, 0.2, 0.3));
}
```

Reports `==` or `!=` between two computed floats. Comparisons with a constant (`x == 0`), the NaN test `x != x` and comparisons inside operator procedures aren't reported. Off by default, because exact comparison is often deliberate.

### float_loop_counter

Finds a `while` loop counted in floats (`while t < 1.0 { t += 0.1; }`).

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

main :: () {
    t := 0.0;

    while t < 1.0 {
        print("%\n", t);
        t += 0.1;
    }
}
```

```diagnostic
warning[float_loop_counter]: `t` counts this loop in floats, so rounding error decides how many times it runs
  --> example.jai:6:11
   |
 6 |     while t < 1.0 {
   |           ^
   |
   = help: count with an integer and compute the float from it: `for i: 0..n-1 { x := start + i * step; }`
```

```jai fixed
#import "Basic";

main :: () {
    for i: 0..9 {
        print("%\n", i * 0.1);
    }
}
```

Adding `0.1` ten times doesn't give `1.0`, so whether a loop with a float counter runs ten times or eleven depends on rounding error, which grows with the number of iterations.

### identical_case_bodies

Finds two cases of a `switch` with the same body, which could list their values together.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

Kind :: enum {
    PNG;
    JPEG;
    WAV;
}

describe :: (kind: Kind) -> string {
    if kind == {
        case .PNG;
            return "image";
        case .JPEG;
            return "image";
        case .WAV;
            return "audio";
    }

    return "";
}

main :: () {
    print("%\n", describe(.PNG));
}
```

```diagnostic
warning[identical_case_bodies]: `case .JPEG` does the same as `case .PNG`
  --> example.jai:13:9
   |
13 |         case .JPEG;
   |         ^^^^^^^^^^
   |
help: list the values together: `case .PNG, .JPEG;`
   |
11 -         case .PNG;
12 -             return "image";
13 -         case .JPEG;
11 +         case .PNG, .JPEG;
   |
```

```jai fixed
#import "Basic";

Kind :: enum {
    PNG;
    JPEG;
    WAV;
}

describe :: (kind: Kind) -> string {
    if kind == {
        case .PNG; #through;
        case .JPEG;
            return "image";
        case .WAV;
            return "audio";
    }

    return "";
}

main :: () {
    print("%\n", describe(.PNG));
}
```

Reports cases with the same body. Off by default, since one case per row is sometimes the clearer table.

### if_not_else

Finds an `if` or `ifx` with a negated condition and an `else`.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

main :: () {
    ready := false;

    if !ready {
        print("waiting\n");
    } else {
        print("going\n");
    }
}
```

```diagnostic
warning[if_not_else]: `if !ready` is negated, with an `else`
  --> example.jai:6:5
   |
 6 |     if !ready {
   |     ^^^^^^^^^
   |
help: test `ready` first and swap the branches
   |
 6 ~     if ready {
 7 ~         print("going\n");
 9 ~         print("waiting\n");
   |
```

```jai fixed
#import "Basic";

main :: () {
    ready := false;

    if ready {
        print("going\n");
    } else {
        print("waiting\n");
    }
}
```

Reports a negated condition with an `else`. Off by default, since putting the exceptional or shorter branch first is often right.

### incomplete_enum_switch

Finds a `switch` on an enum that neither covers every member nor has a default case.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

Shape :: enum {
    CIRCLE;
    SQUARE;
    TRIANGLE;
}

sides :: (kind: Shape) -> int {
    if kind == {
        case .CIRCLE; return 0;
        case .SQUARE; return 4;
    }

    return -1;
}

main :: () {
    print("%\n", sides(.TRIANGLE));
}
```

```diagnostic
warning[incomplete_enum_switch]: this `switch` on `Shape` does not handle .TRIANGLE
  --> example.jai:10:5
   |
10 |     if kind == {
   |     ^^^^^^^^^^^^
   |
   = help: handle them, or add `case;` for the rest, or write `#complete` so the compiler checks the list
```

```jai fixed
#import "Basic";

Shape :: enum {
    CIRCLE;
    SQUARE;
    TRIANGLE;
}

sides :: (kind: Shape) -> int {
    if kind == {
        case .CIRCLE; return 0;
        case .SQUARE; return 4;
        case .TRIANGLE; return 3;
    }

    return -1;
}

main :: () {
    print("%\n", sides(.TRIANGLE));
}
```

Lists the enum members that no case mentions. Mark the switch `#complete` so that the compiler keeps the list complete, or add `case;` to name the fallback.

### large_stack_array

Finds a local fixed array bigger than `max-stack-array-bytes` (default 64 KiB).

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

main :: () {
    scratch: [1 << 20] u8;
    scratch[0] = 1;

    print("%\n", scratch[0]);
}
```

```diagnostic
warning[large_stack_array]: `scratch` is 1 MiB on the stack, past the limit of 64 KiB
  --> example.jai:4:5
   |
 4 |     scratch: [1 << 20] u8;
   |     ^^^^^^^
   |
   = help: allocate it (`NewArray`, `alloc`), use a resizable array, or keep it in a global
```

```jai fixed
#import "Basic";

main :: () {
    scratch := NewArray(1 << 20, u8);
    defer free(scratch.data);
    scratch[0] = 1;

    print("%\n", scratch[0]);
}
```

Locals live on the stack, which is small (a thread's is often 1 MiB or less) and shared with deep recursion, so a local of a megabyte can overflow it, with nothing but a crash to show for it.

### leaked_allocation

Finds a local holding inferred owned storage that is never freed, returned or handed on.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

Parser :: struct {
    depth: int;
}

main :: () {
    parser := New(Parser);
    parser.depth = 3;

    if parser.depth > 2 print("deep\n");
}
```

```diagnostic
warning[leaked_allocation]: `parser` holds memory from `New` that is never freed, returned or handed on
  --> example.jai:8:5
   |
 8 |     parser := New(Parser);
   |     ^^^^^^
   |
help: free it when done, for example `defer free(parser);` right after this line
   |
 9 +     defer free(parser);
   |
```

```jai fixed
#import "Basic";

Parser :: struct {
    depth: int;
}

main :: () {
    parser := New(Parser);
    defer free(parser);
    parser.depth = 3;

    if parser.depth > 2 print("deep\n");
}
```

Reports a local holding newly allocated memory that the procedure never frees, returns or passes on, and a `return`, `break` or `continue` that leaves before it did. An exit is quiet where the local may hold nothing: under a condition that mentions it (`if !x return;`), after `if x { .. }` that always leaves, and, right after `x := read(*r);`, under a member of `r` (`if r.bad return;`). Off by default, since ownership conventions differ and a program that allocates once for its whole run may leak on purpose.

### lossy_xx

Finds `xx` that narrows a number to a smaller type.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

main :: () {
    big := 70000;
    small: u16 = xx big;
    print("%\n", small);
}
```

```diagnostic
warning[lossy_xx]: `xx` converts `s64` to `u16`, which can lose the high bits
  --> example.jai:5:18
   |
 5 |     small: u16 = xx big;
   |                  ^^^^^^
   |
help: write `cast(u16)` to make the conversion visible
   |
 5 ~     small: u16 = cast(u16) big;
   |
```

```jai fixed
#import "Basic";

main :: () {
    big := 70000;
    small: u16 = cast,trunc(u16) big;
    print("%\n", small);
}
```

Reports `xx` converting a number to a type that can't hold every value of it. Constants, `xx` with a modifier and values masked or shifted to fit aren't reported. Off by default, since narrowing with `xx` is ordinary Jai style.

### magic_number

Finds an unexplained number in arithmetic, a comparison or an assignment.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

expires :: (start: int) -> int {
    return start + 86400;
}

main :: () {
    print("%\n", expires(0));
}
```

```diagnostic
warning[magic_number]: magic number `86400` in arithmetic
  --> example.jai:4:20
   |
 4 |     return start + 86400;
   |                    ^^^^^
   |
   = help: name it with a constant (`NAME :: value;`), or add it to `[lint] magic_number_allow`
```

```jai fixed
#import "Basic";

SECONDS_PER_DAY :: 86400;

expires :: (start: int) -> int {
    return start + SECONDS_PER_DAY;
}

main :: () {
    print("%\n", expires(0));
}
```

Reports a decimal literal written directly as an operand of `+ - * / %` or a comparison, or as the value of an assignment (`x = 37;`, `x += 37;`). Off by default.

### neg_cmp_float

Finds `!(a < b)` on floats, which differs from `a >= b` when a value is NaN.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

within :: (x: float, limit: float) -> bool {
    return !(x < limit);
}

main :: () {
    print("%\n", within(1, 2));
}
```

```diagnostic
warning[neg_cmp_float]: `!(x < limit)` is not `x >= limit` when a float is NaN
  --> example.jai:4:12
   |
 4 |     return !(x < limit);
   |            ^^^^^^^^^^^^
   |
help: write the inverted comparison if NaN should not take the branch, or test for NaN explicitly if it should
   |
 4 ~     return x >= limit;
   |
```

```jai fixed
#import "Basic";

within :: (x: float, limit: float) -> bool {
    return x >= limit;
}

main :: () {
    print("%\n", within(1, 2));
}
```

Every comparison with a NaN is false, so `!(a < b)` is true for a NaN where `a >= b` is false.

### shadowed_local

Finds a local variable named like a parameter or another local in an enclosing scope of the same procedure.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

clamp_count :: (count: int) -> int {
    if count > 10 {
        count := 10;
        return count;
    }

    return count;
}

main :: () {
    print("%\n", clamp_count(12));
}
```

```diagnostic
warning[shadowed_local]: `count` shadows the variable of that name declared on line 3
  --> example.jai:5:9
   |
 5 |         count := 10;
   |         ^^^^^
   |
   = help: rename one of them; an assignment here no longer reaches the outer one
```

```jai fixed
#import "Basic";

clamp_count :: (count: int) -> int {
    if count > 10 {
        capped := 10;
        return capped;
    }

    return count;
}

main :: () {
    print("%\n", clamp_count(12));
}
```

Reports a declaration (`name := ...` or `name: T`) in a nested block, loop body or `case` whose name is a parameter or a variable declared earlier in an enclosing block of the same procedure.

### temp_storage_escape

Finds temporary storage (`tprint`, `talloc`, or a procedure returning it) stored in a global or through a pointer, or returned.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

current_label: string;

set_label :: (id: int) {
    current_label = tprint("item %", id);
}

main :: () {
    set_label(1);
    print("%\n", current_label);
}
```

```diagnostic
warning[temp_storage_escape]: `tprint` holds temporary storage, which is reset, but it is kept in a global
  --> example.jai:6:21
   |
 6 |     current_label = tprint("item %", id);
   |                     ^^^^^^^^^^^^^^^^^^^^
   |                     -------------------- temporary storage allocated here
   |
   = help: copy it first (`copy_string`) so it outlives the reset
```

```jai fixed
#import "Basic";

current_label: string;

set_label :: (id: int) {
    free(current_label);
    current_label = sprint("item %", id);
}

main :: () {
    set_label(1);
    print("%\n", current_label);
}
```

Reports temporary memory kept past the reset or restored mark (`auto_release_temp`) that frees it. Off by default, since returning a temporary string from a helper is a common and documented convention. Values baked at compile time are copied out, so a `tprint` in a constant is fine.

### union_read

Finds a union member read without checking which one is live.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

Shape :: struct {
    kind: enum {
        CIRCLE;
        SQUARE;
    };
    union {
        radius: float;
        side: float;
    }
}

circle_area :: (s: Shape) -> float {
    r := s.radius;
    return 3.14159 * r * r;
}

main :: () {
    print("%\n", circle_area(.{ kind = .CIRCLE, radius = 2 }));
}
```

```diagnostic
warning[union_read]: `s.radius` reads a union member, but nothing here says it is the live one
  --> example.jai:15:10
   |
15 |     r := s.radius;
   |          ^^^^^^^^
   |
   = help: check `s.kind` first, or write `s.radius` here before reading it
```

```jai fixed
#import "Basic";

Shape :: struct {
    kind: enum {
        CIRCLE;
        SQUARE;
    };
    union {
        radius: float;
        side: float;
    }
}

circle_area :: (s: Shape) -> float {
    if s.kind != .CIRCLE return 0;
    r := s.radius;
    return 3.14159 * r * r;
}

main :: () {
    print("%\n", circle_area(.{ kind = .CIRCLE, radius = 2 }));
}
```

A union records nothing about which member was written last, so reading one is only as safe as the code around it. Off by default, and turned on in this repository for `stdlib/**` outside tests. A read of `v.m` counts as checked when it is:

- inside an `if`, `while`, `ifx` or `switch` whose condition reads another member of `v` (the tag) or passes `v` to a call (`if is_table(v)`), or after an `&&` or `||` whose left side does;
- after an earlier `if` or `assert(...)` on the tag in an enclosing block (`if v.kind != .TEXT return "";`);
- after the procedure assigns `v` or a place inside one of its union members, declares `v` with a value, or takes `*v` (`XNextEvent(display, *event)` fills it), so a deliberate pun such as `b.f = x; return b.u;` passes;
- in memory reached through a pointer parameter of a `#c_call` or foreign procedure (`info._sifields._sigfault` in a signal handler), which the caller filled;
- part of the union's common initial sequence, the fields every struct member begins with, as in C event unions (`event.type`, `event.xany.window`), which also serve as the tag. Fixed arrays used as padding aren't compared, and two plain members of one type share nothing.

The help names the likely tag: the field all the members begin with if there is one (`e.type`, or `p.pong.id` when only struct members share it), else the holder's first enum or integer field outside the union. Tagged unions aren't reported. The check goes by shape, so testing the wrong tag value still counts. A helper whose caller checks the tag says so with an `assert` on its first line, and a view of a binary format that is deliberately read as several members takes an `allow` with the reason.

### unreachable_declaration

Finds a top-level declaration that nothing reachable from the program's roots uses.

Category `pedantic`, `allow` by default.

An editor fades the code it marks.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

describe :: (n: int) -> string {
    return "number";
}

main :: () {
    print("hello\n");
}
```

```diagnostic
warning[unreachable_declaration]: `describe` is not used by anything reachable from the program's roots
  --> example.jai:3:1
   |
 3 | describe :: (n: int) -> string {
   | ^^^^^^^^
   |
help: delete it, or use it from code that runs
   |
 3 - describe :: (n: int) -> string {
 4 -     return "number";
 5 - }
 6 - 
   |
```

```jai fixed
#import "Basic";

main :: () {
    print("hello\n");
}
```

Follows uses from a program's roots, the entries, tests, benches, build files and examples that `jailint` compiles, and reports top-level declarations nothing reaches. `#run`, `#if`, notes, `#program_export` and the entry point are roots too. A file several programs share is reported only if none of them uses the name, a module's exported names are never reported, and it stays quiet if the program didn't compile cleanly. Off by default.

The editor offers to delete the declaration with the comments directly above it, which `--fix` leaves alone, since what is reachable depends on the roots `jailint` was given.

### unreadable_literal

Finds a long number without `_` separators (`1000000`, `0xdeadbeef`).

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

TIMEOUT :: 1000000;

main :: () {
    print("%\n", TIMEOUT);
}
```

```diagnostic
warning[unreadable_literal]: `1000000` is hard to read without separators
  --> example.jai:3:12
   |
 3 | TIMEOUT :: 1000000;
   |            ^^^^^^^
   |
help: write `1_000_000`
   |
 3 ~ TIMEOUT :: 1_000_000;
   |
```

```jai fixed
#import "Basic";

TIMEOUT :: 1_000_000;

main :: () {
    print("%\n", TIMEOUT);
}
```

Reports a number with no `_` that has six or more decimal digits, eight or more hex digits or nine or more binary ones. Off by default, as the standard library alone has thousands of such constants.

### using_pollution

Finds a `using` of a struct whose members share names with parameters, locals or globals already in scope.

Category `pedantic`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

Style :: struct {
    count: int;
    color: int;
}

draw :: (count: int, using style: Style) -> int {
    return count + color;
}

main :: () {
    print("%\n", draw(1, .{ 2, 3 }));
}
```

```diagnostic
warning[using_pollution]: `using style` brings in `count`, which is already in scope
  --> example.jai:8:22
   |
 8 | draw :: (count: int, using style: Style) -> int {
   |                      ^^^^^^^^^^^^^^^^^^
   |
   = help: list the members that are meant (`using,only(...)`) or write `name.member`
```

```jai fixed
#import "Basic";

Style :: struct {
    count: int;
    color: int;
}

draw :: (count: int, style: Style) -> int {
    return count + style.color;
}

main :: () {
    print("%\n", draw(1, .{ 2, 3 }));
}
```

Reports a `using x;` statement, a `using x: T;` declaration or a `using` parameter whose struct has a member with the name of something already in scope: a parameter, a visible variable, a top-level declaration of the file that isn't a procedure or type, or a member from an earlier `using` in the procedure. The members are the struct's own and those of the structs it `using`s, through pointers too, narrowed by `using,only(...)` and `using,except(...)` (other filters are skipped). Members named `_` or unnamed are ignored, as are macros. Off by default, since structs often share names like `x` or `name` with the variables around them without harm, and there is no fix.

## Restriction

Checks that forbid things a project may choose to avoid. Default: `allow`.

### autocast_in_arg

Finds `xx`, the automatic cast, written as an argument of a call.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

draw :: (x: s32, y: s32) -> s32 {
    return x + y;
}

main :: () {
    width: s64 = 640;

    print("%\n", draw(xx width, 10));
}
```

```diagnostic
warning[autocast_in_arg]: `xx` leaves the target type to the parameter (`s64` to `s32`)
  --> example.jai:10:23
   |
10 |     print("%\n", draw(xx width, 10));
   |                       ^^
   |
help: write `cast(s32)` to say so
   |
10 ~     print("%\n", draw(cast(s32) width, 10));
   |
```

```jai fixed
#import "Basic";

draw :: (x: s32, y: s32) -> s32 {
    return x + y;
}

main :: () {
    width: s64 = 640;

    print("%\n", draw(cast(s32) width, 10));
}
```

`xx` in an argument makes the call depend on the parameter's type. Changing `draw` to take a `float` instead of an `s32` changes what `xx` does at every call, and nothing at the call says so.

### autocast_used

Finds `xx`, the automatic cast, outside a call's arguments.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

main :: () {
    big: s64 = 200;
    small: u8 = xx big;

    print("%\n", small);
}
```

```diagnostic
warning[autocast_used]: `xx` leaves the target type to the context (`s64` to `u8`)
  --> example.jai:5:17
   |
 5 |     small: u8 = xx big;
   |                 ^^
   |
help: write `cast(u8)` to say so
   |
 5 ~     small: u8 = cast(u8) big;
   |
```

```jai fixed
#import "Basic";

main :: () {
    big: s64 = 200;
    small := cast(u8) big;

    print("%\n", small);
}
```

`xx` takes its target type from the context, so the line doesn't say what the value becomes, and changing the type on the left silently changes the conversion on the right.

### excessive_bools

Finds a procedure with more `bool` parameters than `max-bools` (default 3).

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

open :: (path: string, read: bool, write: bool, create: bool, truncate: bool) -> int {
    return path.count;
}

main :: () {
    print("%\n", open("a.txt", true, false, true, false));
}
```

```diagnostic
warning[excessive_bools]: `open` takes 4 `bool` parameters, past the limit of 3
  --> example.jai:3:1
   |
 3 | open :: (path: string, read: bool, write: bool, create: bool, truncate: bool) -> int {
   | ^^^^
   |
   = help: use an enum or a `#flags` enum so each argument says what it sets, or split the procedure
```

```jai fixed
#import "Basic";

Open_Flags :: enum_flags u8 {
    READ;
    WRITE;
    CREATE;
    TRUNCATE;
}

open :: (path: string, flags: Open_Flags) -> int {
    return path.count;
}

main :: () {
    print("%\n", open("a.txt", .READ | .CREATE));
}
```

Reports a procedure with more `bool` parameters than `max-bools`. A parameter counts when its type is written `bool`, or it has none and defaults to `true` or `false`.

### exit_in_module

Finds a module ends the process.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

open_config :: (path: string) -> int {
    if path.count == 0 {
        exit(1);
    }

    return path.count;
}
```

```diagnostic
warning[exit_in_module]: a module should not end the process
  --> example.jai:5:9
   |
 5 |         exit(1);
   |         ^^^^^^^
   |
   = help: return an error and let the program decide whether to exit
```

```jai fixed
#import "Basic";

open_config :: (path: string) -> int, bool {
    if path.count == 0 return 0, false;

    return path.count, true;
}
```

Reports a call in a module that ends the process. A file belongs to a module when it, or a folder above it, has a `module.jai`, with no `tests` or `test` folder in between, since those hold programs that use the module.

### freestanding

Finds code that cannot work, or misbehaves, with no operating system or on a microcontroller.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

main :: () {
    names: [..] string;
    array_add(*names, "ada");

    print("%\n", names.count);
}
```

```diagnostic
warning[freestanding]: `array_add` allocates with the default allocator
  --> example.jai:5:5
   |
 5 |     array_add(*names, "ada");
   |     ^^^^^^^^^^^^^^^^^^^^^^^^
   |
   = help: the default allocator has no heap here: wrap the call in `push_allocator(...)`, or `push_context` with an allocator set
```

```jai fixed
#import "Basic";

main :: () {
    push_allocator(temp);
    names: [..] string;
    array_add(*names, "ada");

    print("%\n", names.count);
}
```

It is for code meant to run with no operating system (`OS == .NONE`), and it reads the code as written, so it works whatever target you lint. Compiling for the target (`jailint -target aarch64-none-elf`) still reports what simply fails to build. Off by default (`restriction`).

```jai
main :: () {
    names: [..] string;
    array_add(*names, "ada");       // the default allocator has no heap here
}
```

It reports:

- **OS-only modules**: an `#import` of a module that asserts its systems and leaves `NONE` out (`Thread`, `Process`, `POSIX`), or that loads or imports one at its top level (`File`, through its unix bindings). The systems are read from the `#assert`, as `jacket doc` shows them, so there's no list to maintain. A top-level `#if` is followed down the branch that holds for `NONE`, an import under `#if` is skipped, and a module that fails for `NONE` without any `#assert` on `OS` isn't found.
- **The default allocator**: `alloc`, `New`, `NewArray`, `array_add` or `tprint` reached from `main`, a `#program_export` procedure or an `@Interrupt` procedure without a `push_allocator` or `push_context` naming a context around the call. Calls into your other files are followed, with the finding at the call that leads there, and calls into the standard library are not.
- **Interrupt handlers that do too much**: in an `@Interrupt` procedure and what it calls, allocation (even with an allocator pushed), `print`, `write_string`, `log`, locks and calls that block (`sleep_milliseconds`, `wait`, `wait_for`).
- **Unbounded stack**: a procedure in a call cycle (once per cycle, at its first member in the file), and one whose locals add up to more than `max-frame-bytes`.
- **Work the CPU can't do**: `float64` arithmetic, or `s64` division in a loop, on a freestanding target whose CPU has no double-precision unit or 64-bit divide. AArch64 has both, so this stays quiet until 32-bit microcontroller CPUs are added.

Turn it on with `-W freestanding` or `[lint.rules] freestanding = "warn"`, and set the frame limit, 1024 bytes by default, in `[lint.freestanding]`:

```toml
[lint.rules]
freestanding = "warn"

[lint.freestanding]
max-frame-bytes = 512
```

### jaic_numeric_type

Finds `s128`, `u128`, `float16` or `float128`, jaic extension number types.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

main :: () {
    total: u128 = 0;
    for 1..10 total += cast(u64) it;
    print("%\n", total);
}
```

```diagnostic
warning[jaic_numeric_type]: `u128` is a jaic extension type
  --> example.jai:4:12
   |
 4 |     total: u128 = 0;
   |            ^^^^
   |
   = help: use a 64-bit integer, or Basic's `S128` and `U128` records
```

`s128`, `u128`, `float16` and `float128` are jaic extension types, and this flags them in code that wants to avoid extensions. Off by default (`restriction`).

### missing_doc

Finds an exported procedure, struct or enum with no doc comment.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

parse :: (text: string) -> int {
    return text.count;
}

main :: () {
    print("%\n", parse("abc"));
}
```

```diagnostic
warning[missing_doc]: the exported procedure `parse` has no doc comment
  --> example.jai:3:1
   |
 3 | parse :: (text: string) -> int {
   | ^^^^^
   |
   = help: describe it in a `//` comment on the lines above
```

```jai fixed
#import "Basic";

// Counts the bytes in `text`.
parse :: (text: string) -> int {
    return text.count;
}

main :: () {
    print("%\n", parse("abc"));
}
```

Reports an exported top-level procedure, struct, enum or union (everything before `#scope_file` or `#scope_module`) with no comment directly above it.

### narrow_pointers

Finds code that assumes 8-byte pointers (high-bit tagging, `*u64` over a pointer).

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

Node :: struct {
    next: *Node;
    value: s32;
}

// A 16-bit tag in the top of the pointer.
tag_of :: (node: *Node) -> u64 {
    return (cast(u64) node) >> 48;
}

main :: () {
    node: Node;
    print("%\n", tag_of(*node));
}
```

```diagnostic
warning[narrow_pointers]: this changes the high half of a 64-bit pointer: the bits do not exist on 32-bit targets
  --> example.jai:10:13
   |
10 |     return (cast(u64) node) >> 48;
   |             ^^^^^^^^^^^^^^^^^^^^^
   |
   = help: a pointer is 4 bytes on 32-bit targets: keep tags in the low bits, or store them next to the pointer
```

```jai fixed
#import "Basic";

Node :: struct {
    next: *Node;
    value: s32;
    tag: u16;
}

// The tag lives next to the pointer.
tag_of :: (node: *Node) -> u16 {
    return node.tag;
}

main :: () {
    node: Node;
    print("%\n", tag_of(*node));
}
```

Off by default. Turn it on for a project that builds for a 32-bit or 16-bit CPU (`[lint.rules] narrow_pointers = "warn"`). It flags:

- a bit operation that reaches bit 32 or above of a value made from a pointer;
- `cast(*u64)` or `cast(*s64)` of a `**T`;
- an integer constant of 2³² or more cast to a pointer.

It reads types only, so it does not depend on `--target`. It does not yet re-evaluate `size_of` constants under a 4-byte pointer, or compare `#foreign` integer widths with the C aliases.

### platform_leak

Finds portable code imports something that asserts an operating system it is not built for.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
P :: #import "POSIX";

main :: () {
    P.getpid();
}
```

```diagnostic
warning[platform_leak]: POSIX is not available on windows
 --> example.jai:1:1
  |
1 | P :: #import "POSIX";
  | ^^^^^^^^^^^^^^^^^^^^ only builds on linux and macos
  |
  = help: guard the import with an `#if OS ==` check, or list this file under `[lint.portability.platforms]`
  = note: the `#assert` at stdlib/POSIX/module.jai:9:9 fails on windows: POSIX requires its documented native platform
```

Reports code meant to build everywhere that imports a module asserting an operating system it won't be built for, such as `#assert OS == .LINUX || OS == .MACOS` in `POSIX`. Otherwise you find out only when someone builds for that system. [Portability settings](../tools/jailint.md#portability-settings) say which code this covers.

### pointer_lifetime

Finds a pointer used after its storage moves or its element becomes invalid.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

main :: () {
    xs: [..] int;

    defer array_free(xs);

    array_add(*xs, 1);
    xs.count = xs.allocated;
    p := *xs[0];

    array_add(*xs, 2);

    print("%\n", p.*);
}
```

```diagnostic
warning[pointer_lifetime]: `p` points into `xs`, which may be resized: array_add(*xs, 2)
  --> example.jai:14:18
   |
10 |     p := *xs[0];
   |          ------ pointer derived here
   ...
12 |     array_add(*xs, 2);
   |     ----------------- `xs` storage invalidated here
   ...
14 |     print("%\n", p.*);
   |                  ^ pointer used here after its storage was invalidated
   |
   = help: take the pointer again after growth, or store an index instead
```

```jai fixed
#import "Basic";

main :: () {
    xs: [..] int;

    defer array_free(xs);

    array_add(*xs, 1);
    first := xs[0];

    array_add(*xs, 2);

    print("%\n", first);
}
```

@experimental. The successor to `pointer_into_resizable`, off by default (`-W pointer_lifetime`). It follows the checked control flow, so it sees every branch, loop, `defer`, labelled jump, `#if` choice and macro expansion the compiler took, for each polymorphic instance.

It fires only when every path from `p := *xs[i]` to a use of `p` passes a call that grows `xs`. What a procedure does to its arguments is inferred from its body and those it calls, through allocators, wrappers and recursion, so `push :: (s: *Stack, v: int) { array_add(*s.items, v); }` grows `s.items` without a note. A call grows only if it does so on every path that returns, one that grows only when out of capacity being a "may" that strict mode reports, and `@GrowsArray` still works as a stated contract.

When the growth is several calls deep, the finding lists the chain (up to seven calls, eliding the middle). A path that takes the pointer again, replaces `xs` or runs inline assembly makes the use unknown, and unknown is quiet. The finding points at the use, with labels where the pointer was derived and at the last invalidating call on each path:

```
12 |     p := *xs[0];
   |          ------ pointer derived here
14 |     grow(*xs);
   |     --------- `xs` storage invalidated here
15 |     sink(p);
   |          ^ pointer used here after its storage was invalidated
```

The pointer is followed through copies in other locals and struct fields, pointer arithmetic, casts and views or strings made from the array (`v: []int = xs;` then `v.data`).

- `*outer[0].inner[0]` points into the inner array, so growing `outer` leaves it alone.
- `*outer[0].inner` points into `outer` and is invalidated.
- A `@GrowsArray` call that returns a pointer into its argument (`p := array_add(*xs);`) counts as a fresh derivation.
- Reading `v.count` or replacing `v.data` after growth is not a use.

Anything reached through a pointer the rule can't resolve is unknown and stays quiet, such as a heap field a callee could rebind, an overlapping union field, or a struct passed as another struct type with `cast(*B) *a` whose member has no twin of the same type at the same offset. A callee that keeps or writes through a pointer argument in a way that can't be followed makes only that argument unknown. `JAILINT_LIFETIME_STATS=1` prints for each file how many bodies were analysed and why others were skipped.

### print_in_module

Finds a module writes to the program's output.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

parse :: (text: string) -> int {
    print("parsing %\n", text);
    return text.count;
}
```

```diagnostic
warning[print_in_module]: a module should not write to the program's output
  --> example.jai:4:5
   |
 4 |     print("parsing %\n", text);
   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
   = help: return the text or an error, or log it, and let the program decide what to print
```

```jai fixed
#import "Basic";

parse :: (text: string) -> int {
    return text.count;
}
```

Reports a module that writes to standard output or error. A file belongs to a module when it, or a folder above it, has a `module.jai`, with no `tests` or `test` folder in between, since those hold programs that use the module.

### todo_marker

Finds a comment with a `TODO`, `FIXME`, `XXX` or `HACK` marker.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

// TODO: handle the empty list
first :: (items: [] int) -> int {
    return items[0];
}

main :: () {
    print("%\n", first(.[1, 2]));
}
```

```diagnostic
warning[todo_marker]: this comment has a `TODO` marker
  --> example.jai:3:1
   |
 3 | // TODO: handle the empty list
   | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
   |
   = help: finish it, or track it outside the source and remove the marker
```

```jai fixed
#import "Basic";

first :: (items: [] int) -> int {
    if items.count == 0 return 0;
    return items[0];
}

main :: () {
    print("%\n", first(.[1, 2]));
}
```

Reports `TODO`, `FIXME`, `XXX` and `HACK` in capitals standing alone, so `TODO:` and `(FIXME)` count while `todo`, `TODOS` and `AUTODOC` don't.

### too_many_arguments

Finds a procedure with more parameters than `max-arguments` (default 7).

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

draw :: (x: int, y: int, w: int, h: int, r: u8, g: u8, b: u8, a: u8) -> int {
    return x + y + w + h + r + g + b + a;
}

main :: () {
    print("%\n", draw(0, 0, 10, 10, 255, 0, 0, 255));
}
```

```diagnostic
warning[too_many_arguments]: `draw` takes 8 parameters, past the limit of 7
  --> example.jai:3:1
   |
 3 | draw :: (x: int, y: int, w: int, h: int, r: u8, g: u8, b: u8, a: u8) -> int {
   | ^^^^
   |
   = help: group parameters that belong together in a struct and pass that
```

```jai fixed
#import "Basic";

Rect :: struct {
    x, y, w, h: int;
}

Color :: struct {
    r, g, b, a: u8;
}

draw :: (rect: Rect, color: Color) -> int {
    return rect.x + rect.y + rect.w + rect.h + color.r + color.g + color.b + color.a;
}

main :: () {
    print("%\n", draw(.{ 0, 0, 10, 10 }, .{ 255, 0, 0, 255 }));
}
```

Reports a procedure with more parameters than `max-arguments`, counting defaulted, baked (`$T`) and variadic ones.

### unchecked_directive

Finds `#no_abc`, `#no_aoc` or `#asm` with no comment saying why.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

sum :: (items: [] int) -> int #no_abc {
    total := 0;
    for items total += it;
    return total;
}

main :: () {
    print("%\n", sum(.[1, 2, 3]));
}
```

```diagnostic
warning[unchecked_directive]: `#no_abc` has no comment saying why it is needed
  --> example.jai:3:31
   |
 3 | sum :: (items: [] int) -> int #no_abc {
   |                               ^^^^^^^
   |
   = help: add a `//` comment on this line or the line above: why the checks are not needed here
```

```jai fixed
#import "Basic";

sum :: (items: [] int) -> int {
    total := 0;
    for items total += it;
    return total;
}

main :: () {
    print("%\n", sum(.[1, 2, 3]));
}
```

Each `#no_abc`, `#no_aoc` and `#asm` needs a comment on its own line or the line above, saying what makes it safe.

### unportable_asm

Finds an `#asm` block in code built for a CPU that cannot hold it.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
first_set :: (x: u64) -> s64 {
    n: s64;

    #asm {
        bsf.q n, x;
    }

    return n;
}

main :: () {
    first_set(8);
}
```

```diagnostic
warning[unportable_asm]: this x86-64 `#asm` block does not build for arm64
  --> example.jai:5:9
   |
 5 |         bsf.q n, x;
   |         ^^^^^^^^^^ x86-64 instructions
   |
   = help: put it in `#if CPU == .X64`, with a plain path in the `else`
```

Reports an `#asm` block in code built for a CPU that can't hold it: x86-64 blocks go under `#if CPU == .X64`, `#asm ARM64` blocks under `#if CPU == .ARM64`, each with a plain path in the `else`. Every file is compiled for each CPU of `[lint.portability] cpus`, so the findings are the same on every machine. A block that only compile time runs isn't reported. A procedure nothing calls is checked; a polymorph or `#expand` that is never used isn't.

### unportable_run

Finds a `#run` that makes a call some machine building the program cannot make; `#run,host` can.

Category `restriction`, `allow` by default.

Off by default; the example is shown with the rule enabled.

```jai example
libc :: #library,system "libc";
access :: (path: *u8, mode: s32) -> s32 #foreign libc;

exists :: (path: string) -> bool {
    return access(path.data, 0) == 0;
}

HAS_VERSION_FILE :: #run exists("version.txt");

main :: () {
    #assert HAS_VERSION_FILE == HAS_VERSION_FILE;
}
```

```diagnostic
warning[unportable_run]: this `#run` calls `access`, which a build for linux cannot make on windows
  --> example.jai:8:21
   |
 5 |     return access(path.data, 0) == 0;
   |            ------ calls `access`
   ...
 8 | HAS_VERSION_FILE :: #run exists("version.txt");
   |                     ^^^^ describes the target
   |
   = help: write `#run,host`, which runs on and describes the build machine
   = note: also calls `access`, which a build for windows cannot make on macos and linux
```

Reports a plain `#run` that makes a call which some machine building the program can't make, such as starting a process: in a cross build it describes the target, and the compiler answers only some of the target's calls on another system. The finding names the call and the machines, with a note for each call on the way there. Calls under an `#if` or branch that the target doesn't take aren't reported, and neither is `#run,host`. Where `#run,host` would change the result (the code reads `OS`, `CPU` and the like), the finding says so. A `#run` that fails doesn't hide the ones after it, and the workspaces a failed build made are checked too. It can't see past a failed `#run` that gives a constant (`X :: #run f();`): that ends the compile, so later constants aren't checked until it's fixed.

With the rule on, every file is compiled for each system of `[lint.portability]` `targets`, and the editor marks the calls on the way in your project's files. Off by default:

```toml
[lint.rules]
unportable_run = "warn"
```

### unused_note

Finds a note that no compile-time code read.

Category `restriction`, `allow` by default.

An editor fades the code it marks.

Off by default; the example is shown with the rule enabled.

```jai example
#import "Basic";

// Nothing in the build reads `@Exported`: the metaprogram that collected these was removed.
answer :: () -> int {
    return 42;
} @Exported

main :: () {
    print("%\n", answer());
}
```

```diagnostic
warning[unused_note]: no compile-time code read the note `@Exported`
  --> example.jai:6:3
   |
 6 | } @Exported
   |   ^^^^^^^^^
   |
help: remove it, or make the metaprogram that reads it part of the check
   |
 6 ~ }
   |
```

```jai fixed
#import "Basic";

answer :: () -> int {
    return 42;
}

main :: () {
    print("%\n", answer());
}
```

Off by default. A note counts as read when compile-time code of the check loaded, copied or compared equal its text (note readers). These notes are not reported:

- notes the compiler reads;
- the [declaration notes](../tools/jailint.md#declaration-notes);
- the notes `jacket test` and the native library build read (`@test`, `@native`);
- `@jailint_allow`;
- notes in a check that did not finish or ran no compile-time code (untrusted).

A note in a file several programs load counts as read when any of them read it.

The editor offers to remove the note. `--fix` leaves it, since whether the note or the metaprogram is wrong is the author's call.
