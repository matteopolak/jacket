# Type info and generated code

`print_tree` knows each node type by hand: for a `Binary_Node` it prints the operator, for a `Call_Node` the function's name, and nothing else. A member added to a node is invisible until someone remembers to print it, and a new node type needs a new case. Every Jai type can describe itself: `type_info(T)` returns a record with the type's kind, size and, for a struct, its members with their names, types, offsets and notes. The same records are available while compiling, so a `#run` can read the node types and write the printer.

This is also how `print` shows a struct it has never seen, and how a serializer or a structure-of-arrays layout can be written once for every struct.

## Types are values

A type is a value of type `Type`. It can be stored, compared, printed and passed to a procedure, and `type_of(x)` gives the type of an expression. The program keeps a list of its node types:

```jai
#import "Basic";

Number_Node :: struct {
    value: int;
}

Binary_Node :: struct {
    left, right: *Number_Node;
}

NODE_TYPES :: Type.[Number_Node, Binary_Node];

main :: () {
    print("%\n", NODE_TYPES);
    for NODE_TYPES print("% takes % bytes\n", it, (cast(*Type_Info) it).runtime_size);

    node: Binary_Node;
    print("node is a Binary_Node: %\n", type_of(node) == Binary_Node);
}
```

`size_of` needs a type known while compiling; a `Type` in a variable is a pointer to its `Type_Info` record, which has the size too.

## Reading a struct's members

`type_info(T)` returns a pointer to a `Type_Info` record. For a struct it is a `Type_Info_Struct`, whose `members` list each field, constants included (their `flags` have `CONSTANT`). Text after `@` on a member is a note, stored in `notes` for code like this to read. One polymorphic procedure prints every member of any node, and follows the members that point at other nodes:

```jai
#import "Basic";

Number_Node :: struct {
    value: int;
    source: string; @NoDump
}

Pair_Node :: struct {
    label: string;
    left, right: *Number_Node;
}

dump_fields :: (node: *$T, depth := 0) {
    print("%\n", T);

    for member: type_info(T).members {
        if array_find(member.notes, "NoDump") continue;

        field := (cast(*u8) node) + member.offset_in_bytes;
        for 0..depth print("  ");
        print("%: ", member.name);

        if cast(Type) member.type == *Number_Node {
            dump_fields((cast(**Number_Node) field).*, depth + 1);
        } else {
            print("%\n", Any.{ member.type, field });
        }
    }
}

main :: () {
    a := Number_Node.{ value = 1, source = "1" };
    b := Number_Node.{ value = 2, source = "2" };
    pair := Pair_Node.{ label = "sum", left = *a, right = *b };
    dump_fields(*pair);
}
```

`field` is the member's address: the node's address plus the member's offset. Each plain member is wrapped in an `Any`, which is a type record and a pointer to a value; `print` reads the record to decide how to show the value. Notes are never interpreted by the compiler, so `@NoDump` means whatever the code that reads it decides.

## `Any`

A parameter of type `..Any` takes values of every type, each with its type record attached. That is how `print` is declared:

```jai
#import "Basic";

kinds :: (values: ..Any) {
    for values print("% is %, % bytes\n", it, it.type.type, it.type.runtime_size);
}

main :: () {
    kinds(42, "width", 2.5, true);
}
```

`it.type.type` is the kind of type (`INTEGER`, `STRING`, `STRUCT` and so on), the field a procedure switches on to handle each kind. An `Any` does not copy or own its value: it points at it, so it is valid only as long as the value is.

## Writing code from types

`dump_fields` needs the node's real type, but the tree holds `*Node`, whose kind is only known at run time. Something has to switch on the kind and cast to the right type, one case per node type. A `#run` can write that switch from `NODE_TYPES`, and `#insert` compiles it:

```jai
#import "Basic";

Node_Kind :: enum { NUMBER; NEGATE; }

Node :: struct {
    kind: Node_Kind;
}

Number_Node :: struct {
    KIND :: Node_Kind.NUMBER;
    using #as base: Node;
    value: int;
}

Negate_Node :: struct {
    KIND :: Node_Kind.NEGATE;
    using #as base: Node;
    operand: *Node;
}

NODE_TYPES :: Type.[Number_Node, Negate_Node];

// Writes `dump`, with one case per type in NODE_TYPES.
dump_procedure :: () -> string {
    builder: String_Builder;
    append(*builder, "dump :: (node: *Node, depth := 0) {\n    if #complete node.kind == {\n");
    for NODE_TYPES print_to_builder(*builder, "        case %1.KIND; dump_fields(cast(*%1) node, depth);\n", it);
    append(*builder, "    }\n}\n");
    return builder_to_string(*builder);
}

#insert #run dump_procedure();

dump_fields :: (node: *$T, depth: int) {
    print("%\n", T);

    for member: type_info(T).members {
        type := cast(Type) member.type;
        if member.flags & .CONSTANT || type == Node continue;

        field := (cast(*u8) node) + member.offset_in_bytes;
        for 0..depth print("  ");
        print("%: ", member.name);

        if type == *Node dump((cast(**Node) field).*, depth + 1);
        else print("%\n", Any.{ member.type, field });
    }
}

main :: () {
    seven := Number_Node.{ kind = .NUMBER, value = 7 };
    negated := Negate_Node.{ kind = .NEGATE, operand = *seven };
    dump(*negated);

    print("\nthe generated text:\n%", dump_procedure());
}
```

`dump_fields` skips `KIND` because it is a constant, and `base` because every node has one. `dump` and `dump_fields` call each other, one generated and one written by hand. The generated switch is `#complete`, so a node kind added to `Node_Kind` but not to `NODE_TYPES` stops the build at the switch.

Generated text should be a last resort: error messages point into it, and an editor cannot follow it. A polymorphic procedure, `#if` or a macro are easier to read when they can do the job; here the switch is the one part they can't write. The standard library's [Soa](../../stdlib/Soa) module generates a structure of arrays from a struct's members the same way.

## Keeping type info small

Type info that a program reads is stored in the executable. Only the records the program needs are kept, and a struct can opt out of more ([Reflection and type info](../metaprogramming/reflection-and-type-info.md)). While compiling, a metaprogram sees every declaration as it is type-checked, and can generate code for all structs with a given note instead of one at a time ([Metaprograms](metaprograms.md)).

## The calculator so far

`print_tree` is gone. `dump` is generated from `NODE_TYPES`, and `dump_fields` prints every member of a node. `Call_Node.function` is marked `@NoDump`, since a procedure's address says nothing useful. A member added to a node now shows up in the dump with no other change:

```jai program=calculator/type-info.jai
// The node types dump knows. A new node type goes here.
NODE_TYPES :: Type.[Number_Node, Binary_Node, Call_Node];

// Writes `dump`, with one case per type in NODE_TYPES.
dump_procedure :: () -> string {
    builder: String_Builder;

    append(*builder, "dump :: (node: *Node, depth := 0) {\n    if #complete node.kind == {\n");
    for NODE_TYPES print_to_builder(*builder, "        case %1.KIND; dump_fields(cast(*%1) node, depth);\n", it);

    append(*builder, "    }\n}\n");

    return builder_to_string(*builder);
}

#insert #run dump_procedure();

// Prints every member of a node, and the nodes it points to below it.
dump_fields :: (node: *$T, depth: int) {
    print("%\n", T);

    for member: type_info(T).members {
        if member.flags & .CONSTANT continue; // KIND

        type := cast(Type) member.type;
        if type == Node || array_find(member.notes, "NoDump") continue;

        field := (cast(*u8) node) + member.offset_in_bytes;

        for 0..depth print("  ");

        print("%: ", member.name);

        if type == *Node {
            dump((cast(**Node) field).*, depth + 1);
        } else if type == [] *Node {
            print("\n");

            for (cast(*[] *Node) field).* {
                for 0..depth print("  ");
                print("- ");
                dump(it, depth + 2);
            }
        } else {
            print("%\n", Any.{ member.type, field });
        }
    }
}
```

The calculator is complete as a program; what remains is how it is built. `FUNCTION_NAMES` from [Running code while compiling](compile-time.md) is still a list kept by hand, and nothing checks that a builtin follows the calculator's conventions. The next chapter builds it with a metaprogram that finds the builtins itself.

The [reflection reference](../metaprogramming/reflection-and-type-info.md) lists every `Type_Info` variant and its fields.
