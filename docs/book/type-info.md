# Type info and generated code

When a line comes out with the wrong answer, the thing you want to look at is the tree. `print_node` shows it on one line, with each kind of node written out by hand, and it only shows what somebody decided to include. The compiler already knows every member of every node type, its name, its type and where it sits, and a program can ask.

## Types are values

A type can be used like any other constant: put in an array, compared, passed to a procedure that runs at compile time. Its Jai type is `Type`. Every type also has a record describing it, a `Type_Info`, which holds the general category and the size, and has richer variants for structs, enums, arrays and so on:

```jai
#import "Basic";

Pair :: struct {
    a, b: int;
}

TYPES :: Type.[u8, string, Pair];

main :: () {
    for TYPES print("% takes % bytes\n", it, (cast(*Type_Info) it).runtime_size);

    print("%\n", type_of(3.5) == float64);
}
```

## Looking at a struct's members

`type_info(T)` gives the most specific record for `T`, so for a struct it has a `members` array. Each member carries its name, type, offset in bytes and any notes, which are the `@Words` written after a declaration. The compiler records notes and attaches no meaning to them, leaving that to whoever reads them:

```jai
#import "Basic";

Column :: struct {
    title: string;
    width: int; @Hidden
    values: [] int;
}

main :: () {
    for type_info(Column).members {
        print("% at %: % %\n", it.name, it.offset_in_bytes, cast(Type) it.type, it.notes);
    }
}
```

## `Any`

An `Any` is a pointer to a value together with the pointer to its type's record. It's how `print` accepts anything you give it, and you can write procedures that do the same, with `..Any` for any number of arguments:

```jai
#import "Basic";

describe :: (values: ..Any) {
    for values print("% is %, % bytes\n", it, it.type.type, it.type.runtime_size);
}

main :: () {
    describe(42, "width", 2.5, true);
}
```

## A printer for any node

Those pieces are enough to print a node without knowing which one it is. The procedure takes the node with its concrete type, walks the members, and finds each value by adding the member's offset to the node's address. Pointers to other nodes are followed, and everything else is wrapped in an `Any` and handed to `print`:

```jai fragment program=../examples/type-info/calc/modules/Calc/dump.jai
    for member: type_info(T).members {
        if member.flags & .CONSTANT continue; // KIND

        type := cast(Type) member.type;
        if type == Node || array_find(member.notes, "NoDump") continue;

        address := (cast(*u8) node) + member.offset_in_bytes;
```

`Call_Node` keeps the address of a procedure, which would be noise in the output, so the declaration marks it:

```jai fragment program=../examples/type-info/calc/modules/Calc/parse.jai
    function: Builtin; @NoDump
```

What's left is choosing the concrete type from a `*Node`, which takes one `case` per node type, all alike. That is a job for `#insert`, fed from a list of the types:

```jai fragment program=../examples/type-info/calc/modules/Calc/dump.jai
// The node types `dump` knows. A new node type goes here.
NODE_TYPES :: Type.[Number_Node, Binary_Node, Call_Node];

#insert #run dump_procedure();

// Writes `dump`, with one case for each type in NODE_TYPES.
dump_procedure :: () -> string {
    builder: String_Builder;

    append(*builder, "dump :: (node: *Node, depth := 0) {\n    if #complete node.kind == {\n");
    for NODE_TYPES print_to_builder(*builder, "        case %1.KIND; dump_members(cast(*%1) node, depth);\n", it);
    append(*builder, "    }\n}\n");

    return builder_to_string(*builder);
}
```

The generated switch is `#complete`, so adding a kind of node and forgetting to put it in the list is a compile error. `calculate` calls `dump` when the module is imported with `SHOW_TREE = true`, though not while it's running the `#assert` checks, which `#compile_time` is there to detect:

```jai fragment program=../examples/type-info/calc/modules/Calc/module.jai
    #if SHOW_TREE {
        // Not for the #assert checks, which call this during compilation.
        if !#compile_time dump(tree);
    }
```

```console cwd=../examples/type-info/calc
$ jacket run tree.jai
❯ calc  aarch64-apple-darwin · jaic 0.47.0
  front end                 43 ms   45%
  compile-time code        0.7 ms    1%
  prepare output           3.5 ms    4%
  codegen                   21 ms   22%  cranelift 0.134.4 · 10 threads
  link                      28 ms   29%  ld 27106.1 (Apple)
  output                 target/out/host/debug/tree
✓ built debug [unoptimized] in 0.10 s
  running    target/out/host/debug/tree
Binary_Node
  op: MULTIPLY
  left: Call_Node
    name: max
    args:
    - Number_Node
        value: 2
    - Number_Node
        value: 4
  right: Number_Node
    value: 3
= 12
```

## What it costs

`Type_Info` records are data in your executable, which is what lets a running program ask these questions, and a large struct can produce a surprising amount of it. If you have a type that nobody will ever inspect, `#type_info_none` after its closing brace drops the member records, and printing such a value then shows no members:

```jai
#import "Basic";

Glyphs :: struct {
    count: int;
    atlas: [1024] u8;
} #type_info_none

main :: () {
    glyphs := Glyphs.{ count = 2 };
    print("% %\n", type_info(Glyphs).members.count, glyphs);
}
```

The reference page on [type information](../spec/types/type-info.md) lists the other controls.
