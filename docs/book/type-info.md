# Type info and generated code

Every Jai type can describe itself. `type_info(T)` returns a record with the type's kind, size and, for a struct, its members with their names, types, offsets and notes. The same records are available while compiling, so a `#run` can read a struct and write new code from it. This is how `print` shows a struct it has never seen, and how a serializer or a structure-of-arrays layout can be written once for every struct.

## Types are values

A type is a value of type `Type`. It can be stored, compared, printed and passed to a procedure, and `type_of(x)` gives the type of an expression:

```jai
#import "Basic";

main :: () {
    kinds: [3] Type = .[int, string, type_of(2.5)];
    print("%\n", kinds);

    x := 7;
    print("x is an int: %\n", type_of(x) == int);
    print("% bytes\n", size_of(type_of(x)));
}
```

## Reading a struct's members

`type_info(T)` returns a pointer to a `Type_Info` record. For a struct it is a `Type_Info_Struct`, whose `members` list each field. Text after `@` on a member is a note, stored in `notes` for code like this to read:

```jai
#import "Basic";

Particle :: struct {
    x, y: float;
    alive: bool;
    tag: string; @NoSave
}

save :: (value: $T) -> string {
    builder: String_Builder;

    for member: type_info(T).members {
        if array_find(member.notes, "NoSave") continue;

        field := Any.{ member.type, (cast(*u8) *value) + member.offset_in_bytes };
        print_to_builder(*builder, "%=% ", member.name, field);
    }

    return builder_to_string(*builder,, temp);
}

main :: () {
    p := Particle.{ x = 1, y = 2, alive = true, tag = "spark" };
    print("%\n", save(p));
}
```

`save` works for any struct. Each field is wrapped in an `Any`, which is a type record and a pointer to a value; `print` reads the record to decide how to show the value. Notes are never interpreted by the compiler, so `@NoSave` means whatever the code that reads it decides.

## Any

A parameter of type `..Any` takes values of every type, each with its type record attached. That is how `print` is declared:

```jai
#import "Basic";

kinds :: (values: ..Any) {
    for values print("% is %, % bytes\n", it, it.type.type, it.type.runtime_size);
}

main :: () {
    kinds(42, "hi", 2.5, true);
}
```

`it.type.type` is the kind of type (`INTEGER`, `STRING`, `STRUCT` and so on), the field a procedure switches on to handle each kind. An `Any` does not copy or own its value: it points at it, so it is valid only as long as the value is.

## Writing code from a type

A `#run` can read type info too, and `#insert` compiles the text it returns. Together they let a struct be generated from another one. This structure of arrays stores each member of `T` in an array of its own, the layout that suits a loop reading one member of many elements:

```jai
#import "Basic";

Particle :: struct {
    x, y: float;
    alive: bool;
}

soa_members :: ($T: Type, count: int) -> string {
    builder: String_Builder;

    for type_info(T).members {
        print_to_builder(*builder, "%: [%] %;\n", it.name, count, cast(Type) it.type);
    }

    return builder_to_string(*builder);
}

Soa_Of :: struct (T: Type, N: int) {
    #insert #run soa_members(T, N);
}

main :: () {
    particles: Soa_Of(Particle, 4);
    particles.x[1] = 5;
    particles.alive[1] = true;

    print("x: %\nalive: %\n", particles.x, particles.alive);
    print("generated:\n%", soa_members(Particle, 4));
}
```

`Soa_Of(Particle, 4)` runs `soa_members` once while compiling and declares `x: [4] float32;`, `y: [4] float32;` and `alive: [4] bool;` in the new struct. Add a member to `Particle` and the arrays follow. The standard library's [Soa](../../stdlib/Soa) module is a complete version, with indexing that reads and writes whole elements and a `for_expansion` for looping.

Generated text should be a last resort: error messages point into it, and an editor cannot follow it. A polymorphic procedure, `#if` or a macro are easier to read when they can do the job.

## Keeping type info small

Type info that a program reads is stored in the executable. Only the records the program needs are kept, and a struct can opt out of more ([Reflection and type info](../metaprogramming/reflection-and-type-info.md)). While compiling, a metaprogram sees every declaration as it is type-checked, and can generate code for all structs with a given note instead of one at a time ([Metaprograms](metaprograms.md)).
