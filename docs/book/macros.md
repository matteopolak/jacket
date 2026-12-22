# Macros and custom iteration

The parser has a shape that keeps coming back. It reads something, checks whether that failed, and if it did, returns from where it is. It checks that the next token is the one it wants, and if not, records an error and returns. We'd like to give each of those a name, but a procedure can't do the job, since `return` inside a procedure only leaves that procedure.

## Macros

A procedure marked `#expand` is a macro. Its body is expanded where it's called, which by itself only saves a call, but it also makes a few things possible that no procedure can do. The first is returning from the caller, written `return,invoker`:

```jai
#import "Basic";

require :: (condition: bool, message: string) #expand {
    if !condition {
        print("%\n", message);
        return,invoker false;
    }
}

admit :: (age: int) -> bool {
    require(age >= 18, "too young");
    return true;
}

main :: () {
    print("% %\n", admit(30), admit(12));
}
```

`false` there is `admit`'s return value. In the calculator, two small macros take care of the repeated lines:

```jai fragment program=../examples/macros/calc/modules/Calc/parse.jai
// Takes a token of the given kind, or makes the calling procedure fail.
expect :: (p: *Parser, kind: Token_Kind, message: string) #expand {
    if peek(p).kind != kind return,invoker fail(p, message);
    next(p);
}

// The node, or a `return null` from the calling procedure.
try :: (node: *Node) -> *Node #expand {
    if !node return,invoker null;
    return node;
}
```

With them, the case for a parenthesized expression is three lines that say what it expects:

```jai fragment program=../examples/macros/calc/modules/Calc/parse.jai
            inner := try(read_sum(p));
            expect(p, .RIGHT_PAREN, "expected `)`");
```

## Reaching into the caller's scope

Names are otherwise kept apart. A variable declared inside a macro is invisible to the caller, and the macro can't see the caller's locals, so expanding one can't capture a name by accident. When that is what you want, you ask for the caller's scope with a parameter whose default is `#scope_caller`:

```jai
#import "Basic";

count_line :: (caller := #scope_caller) #expand {
    caller.lines += 1;
}

open_tag :: (name: string, caller := #scope_caller) #expand {
    print("<%>\n", name);
    defer,scope(caller) print("</%>\n", name);
}

main :: () {
    lines := 0;

    {
        open_tag("b");
        print("bold\n");
        count_line();
    }

    print("lines: %\n", lines);
}
```

A plain `defer` in `open_tag` would run when the macro's own body ended, closing the tag immediately. `defer,scope(caller)` attaches it to the block that made the call, so one line opens something and arranges for it to be closed.

The value `caller` has the type `Scope`. A macro can hand it to another macro, which is how a helper gets at the scope of whoever called the outer one, and `caller.name` finds `name` the way code written there would. You will also come across the older spelling with a backtick, as in `` `return `` or `` `lines += 1 ``, which still compiles with a deprecation warning.

## Code as a parameter

`#code` wraps a piece of syntax in a value of type `Code` without running it, and a macro that takes one decides where to `#insert` it. That covers the case of doing something before and after a block of the caller's:

```jai
#import "Basic";

// Runs `body` with temporary storage as the allocator, then reclaims it.
scratch :: (body: Code) #expand {
    push_allocator(temp);
    #insert body;
    reset_temporary_storage();
}

main :: () {
    total := 0;

    for string.["max(1, 2)", "3 * 3"] {
        scratch(#code {
            copy := sprint("%", it); // allocated from temp
            total += copy.count;
        });
    }

    print("% characters\n", total);
}
```

The inserted code is compiled with the names visible where it was written, `it` and `total` included, and not with the macro's.

## `for` over your own types

When you write `for x: thing` and `thing` isn't an array or a range, the compiler looks for a macro called `for_expansion` that takes its type. The macro receives the loop body as `Code`, and its job is to run that body once per element. Here is one for a small ring buffer:

```jai
#import "Basic";

Ring :: struct {
    items: [4] int;
    start, count: int;
}

for_expansion :: (ring: *Ring, body: Code, flags: For_Flags, iterators: Scope, body_scope: Scope) #expand {
    for i: 0..ring.count - 1 {
        it := ring.items[(ring.start + i) % ring.items.count];
        it_index := i;
        #scope_bind(iterators)(it, it_index);
        #insert,scope(body_scope) body;
    }
}

main :: () {
    ring := Ring.{ items = .[30, 40, 10, 20], start = 2, count = 4 };

    for ring print("% ", it);

    for value, i: ring {
        if value > 25 {
            print("\nfirst over 25 is number %\n", i);
            break;
        }
    }
}
```

The parameter list is fixed. `#scope_bind` publishes the macro's `it` and `it_index` to the `iterators` scope, under whatever names the loop asked for, and `#insert,scope(body_scope)` compiles the body where those names are visible. `flags` says whether the loop was written `for *` or `for <`, which this one ignores. A `break` in the body leaves the macro's loop, so it behaves as you'd hope. A second way of walking the same type is just another macro with its own name, picked at the loop with `for :newest_first ring`.

In the calculator, the things worth walking are the operands of a node, two for a binary operator and any number for a call. With a `for_expansion` for `*Node` that gathers them, evaluating a call no longer needs to know where they're kept:

```jai fragment program=../examples/macros/calc/modules/Calc/evaluate.jai
            values: [..] float64;
            for node array_add(*values, evaluate(it));

            return call.function(values);
```

The expansion itself is the ring buffer's with a switch on the node's kind in front:

```jai fragment program=../examples/macros/calc/modules/Calc/evaluate.jai
    if node.kind == {
        case .BINARY;
            binary := cast(*Binary_Node) node;
            pair = .[binary.left, binary.right];
            operands = pair;

        case .CALL;
            operands = (cast(*Call_Node) node).args;
    }
```

The program prints what it did before:

```console cwd=../examples/macros/calc
$ jacket run main.jai
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 24 ms   45%
  compile-time code        1.2 ms    2%
  prepare output           2.1 ms    4%
  codegen                  8.5 ms   16%  cranelift 0.134.4 · 10 threads
  link                      17 ms   33%  ld 27106.1 (Apple)
  output                 target/out/host/debug/main
✓ built debug [unoptimized] in 0.06 s
  running    target/out/host/debug/main
$1 = 14
$2 = 2.5
$3 = 11.5
$4 = 35
  2 * (3 +
          ^ expected a number
  depth + 1
  ^^^^^ unknown name
((14 + 2.5) / 3)
  14 + 2.5 -> 16.5
  16.5 / 3 -> 5.5
= 5.5
history, newest first:
  $4 = 35
  $3 = 11.5
  $2 = 2.5
  $1 = 14
```

There's no iterator object or callback behind any of this, only the `for` that the macro wrote with your body pasted into it. The reference covers [macros](../spec/macros/macros.md) and [scope values](../spec/macros/scope-values.md) in more detail.
