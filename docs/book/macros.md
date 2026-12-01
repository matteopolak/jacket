# Macros and custom iteration

A Jai macro is a procedure marked `#expand`. Each call inserts its body at the call site and checks it there, where it can read and declare the caller's variables, return from the caller and schedule the caller's `defer`s. Macros are also how `for` works over your own data structures.

## Reaching into the caller

Inside a macro, a name written with a backtick in front refers to the caller's scope. `` `return `` returns from the procedure that called the macro, which gives early-exit error checks without exceptions:

```jai
#import "Basic";

check :: (ok: bool, step: string) #expand {
    if !ok {
        print("  % failed\n", step);
        `return false;
    }
}

load :: (name: string) -> bool {
    print("loading %\n", name);
    check(name.count > 0, "name check");
    check(name != "broken.txt", "parse");
    print("  loaded %\n", name);
    return true;
}

main :: () {
    load("a.txt");
    load("broken.txt");
}
```

A plain procedure could print the message, but it could not make `load` return. Names without a backtick, such as `ok` and `step`, belong to the macro and cannot clash with the caller's.

A backtick declaration adds a variable to the caller's scope, and `` `defer `` runs at the end of the caller's block rather than the macro's. Together they set up a resource and its cleanup in one line:

```jai
#import "Basic";

scratch :: (size: int) #expand {
    `buffer := NewArray(size, u8);
    `defer {
        array_free(`buffer);
        print("freed % bytes\n", size);
    }
}

main :: () {
    {
        scratch(64);
        buffer[0] = 1;
        print("using % bytes\n", buffer.count);
    }

    print("after the block\n");
}
```

`buffer` is declared by the macro and used by `main`. The buffer is freed when `main`'s inner block ends.

## Code as an argument

`#code` turns a piece of syntax into a value of type `Code` without running it. A macro that takes a `Code` parameter inserts it with `#insert`, wherever and as often as it likes. The inserted code is compiled in the caller's scope, so it sees the caller's variables:

```jai
#import "Basic";

step :: (label: string, body: Code) #expand {
    print("start %\n", label);
    #insert body;
    print("end %\n", label);
}

main :: () {
    total := 0;

    step("summing", #code {
        for 1..1000 total += it;
    });

    print("total is %\n", total);
}
```

A `Code` value can also be read and rewritten by compile-time code through the `Compiler` module, and `#insert` accepts a string as well ([Running code while compiling](compile-time.md)).

## for over your own types

`for x: value` looks for a macro named `for_expansion` whose first parameter takes the type of `value`. It receives the value (or a pointer to it), the loop body as `Code`, and flags such as whether the loop was written `for *` or `for <`. The macro declares `it` and `it_index` in the caller with backticks and inserts the body for each element:

```jai
#import "Basic";

Node :: struct {
    value: int;
    next: *Node;
}

List :: struct {
    first: *Node;
}

for_expansion :: (list: *List, body: Code, flags: For_Flags) #expand {
    node := list.first;
    index := 0;

    while node {
        defer {
            node = node.next;
            index += 1;
        }

        `it := node.value;
        `it_index := index;
        #insert body;
    }
}

evens :: (list: *List, body: Code, flags: For_Flags) #expand {
    for value, index: list {
        if value % 2 continue;
        `it := value;
        `it_index := index;
        #insert body;
    }
}

main :: () {
    c := Node.{ 30, null };
    b := Node.{ 25, *c };
    a := Node.{ 10, *b };
    list := List.{ *a };

    for list {
        if it == 25 continue;
        print("[%] %\n", it_index, it);
    }

    for value, index: list print("%:% ", index, value);
    print("\n");

    for :evens list print("even % at %\n", it, it_index);
}
```

`break` and `continue` in the body act on the macro's own loop. A `continue` skips the rest of that pass, which is why the step to the next node sits in a `defer`: it runs on every pass, however the pass ends. Naming the loop variables (`for value, index: list`) works as it does for arrays. `for :evens list` picks a differently named expansion macro, so one type can be walked several ways.

The loop compiles to the `while` the macro wrote, with the body pasted in: there is no iterator object, no closure and no call per element. The standard library's [Soa](../../stdlib/Soa) module uses a `for_expansion` to loop over a structure of arrays as if it were an array of structs.

The [macros reference](../language/macros-and-custom-iteration.md) lists the remaining rules, such as which names a backtick can reach and how expansions forward to each other.
