# The context and allocators

Each line the calculator reads allocates an array of tokens and then a node for every number and operator. The array is freed, the nodes never are, and the error messages aren't either. For six lines of input nobody would notice, but a calculator that sits in a loop reading from a user would grow for as long as it ran.

## Pointers

`*x` takes the address of `x`, and `*int` is the type of a pointer to an `int`, so the star reads as "pointer to" in both places. To get at the value behind a pointer you write `p.*`. There is no pointer-specific member operator, as we saw with `lexer.pos`, and a pointer that hasn't been given anything is `null`.

```jai
#import "Basic";

add_to :: (counter: *int, amount: int) {
    counter.* += amount;
}

main :: () {
    total := 10;
    add_to(*total, 5);

    nothing: *int;
    print("total %, nothing is null: %\n", total, nothing == null);
}
```

## Allocating and freeing

`New(Some_Type)` allocates room for one value on the heap, initializes it and returns a pointer, and `free` releases it. There is no garbage collector and nothing is freed because a variable went out of scope, so for a structure made of many allocations somebody has to walk it:

```jai
#import "Basic";

Node :: struct {
    left, right: *Node;
}

join :: (left: *Node, right: *Node) -> *Node {
    node := New(Node);
    node.left = left;
    node.right = right;

    return node;
}

free_tree :: (node: *Node) -> freed: int {
    if !node return 0;

    freed := 1 + free_tree(node.left) + free_tree(node.right);
    free(node);

    return freed;
}

main :: () {
    tree := join(New(Node), join(New(Node), New(Node)));
    print("freed % nodes\n", free_tree(tree));
}
```

We could write the same thing for the calculator, with a case for each kind of node, and remember to extend it for every kind we add. But nothing in a line's tree is wanted once its answer has been printed, and that suggests a different approach, which is to put everything a line allocates in one region and throw the region away. To do that we need to tell `New`, `array_add` and the string builder where to get their memory, without adding a parameter to every procedure that calls them.

## The context

Every Jai procedure receives a hidden argument called `context`, a struct that's handed on to whatever it calls. It holds, among other things, the allocator that `New` uses and the logger that `log` writes through. You can change a copy and make it current for a block with `push_context`:

```jai
#import "Basic";

save :: () {
    log("saving");
}

main :: () {
    tagged := context;
    tagged.logger = (message: string, data: *void, info: Log_Info) {
        print("[calc] %\n", message);
    };

    push_context tagged {
        save();
    }

    save();
}
```

`save` didn't change between the two calls and has no parameter for any of this. It logs through whatever it was handed. That goes for every library you call as well, so you can redirect its allocations and log messages from the outside.

## Adding your own members

The trace flag had the same problem as the allocator: one `print` in `evaluate` wants it, and every procedure on the way there had to carry it. `#add_context` declares a new member of the context for the whole program, with an optional starting value:

```jai program=calculator/memory.jai
// Set for one call with `,, calc_trace = true`.
#add_context calc_trace: bool;
```

```jai program=calculator/memory.jai
            if context.calc_trace print("  % % % -> %\n", a, symbol(op), b, result);
```

With that, the `Show` flags and the parameters that passed them down are gone, and `calculate` looks at the context directly. To change a member for just one call, write it after two commas in the argument list:

```jai program=calculator/memory.jai
    value, error := calculate("($1 + $2) / 3", variables, history,, allocator = temp, calc_trace = true);

    print("= %\n", value);
```

The settings apply to that call and everything underneath it, and the caller's context is as it was afterwards.

## Allocators

An allocator is a procedure and a pointer to whatever data it works with. The procedure is asked to allocate, resize or free according to a mode, which makes it easy to wrap an existing allocator in one that watches. Here is one that counts, installed with `push_allocator` for the rest of its block:

```jai
#import "Basic";

Counts :: struct {
    allocations: int;
    frees: int;
}

counting :: (mode: Allocator_Mode, size: s64, old_size: s64, old_memory: *void, data: *void) -> *void {
    counts := cast(*Counts) data;
    if mode == .ALLOCATE counts.allocations += 1;
    if mode == .FREE counts.frees += 1;

    inner := context.default_allocator;

    return inner.proc(mode, size, old_size, old_memory, inner.data);
}

main :: () {
    counts: Counts;
    kept: *int;

    {
        push_allocator(.{ counting, *counts });

        kept = New(int);
        released := New(int);
        free(released);
    }

    print("% allocations, % frees, and kept is still %\n", counts.allocations, counts.frees, kept.*);
}
```

A counter like this is a quick way to find out whether the calculator, or anything else, gives back what it takes. Change the example to free `kept` as well and the numbers agree.

## Temporary storage

The region we were after already exists. `temp` is an allocator that hands out memory from a block in the context by moving a marker forward, which is about as cheap as allocation gets. It ignores requests to free individual pieces, and `reset_temporary_storage` reclaims all of it at once.

In the calculator, `main` runs each line with `temp` as the allocator and resets when the line is finished with:

```jai program=calculator/memory.jai
    for split(trim(INPUT), "\n") {
        // Everything one line allocates comes from temporary storage.
        value, error := calculate(it, variables, history,, allocator = temp);

        if error {
            print("%\n", error);
        } else {
            array_add(*history, value);
            print("$% = %\n", history.count, value);
        }

        reset_temporary_storage();
    }
```

Nothing inside `calculate` had to change for this, and its `array_free` could be dropped, since the tokens now go wherever everything else does. Where the reset goes matters, though. The error message lives in temporary storage too, so it has to be printed first. The history outlives the line, and it stays safe because it's appended to outside the call, with the ordinary allocator, which the array remembers from its first `array_add`.

`tprint` is `sprint` into temporary storage, which is handy for a string you're about to print or compare and then forget. Programs that run in a loop, a game drawing frames for instance, usually reset temporary storage once on each pass.

The reference pages on [the context](../spec/memory/context.md) and [allocators](../spec/memory/allocators.md) describe the rest.
