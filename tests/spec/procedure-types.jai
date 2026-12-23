// Conformance checks for docs/spec/procedures/procedure-types.md.
#import "Basic";

// Procedure type syntax: argument types in parentheses, each with or without a name, then an
// arrow and the result type. An empty result list may be left out.
Callback :: #type (value: *int) -> void;
Binary :: #type (int, int) -> int;
Short_Form :: #type (int, int);
Long_Form :: #type (int, int) -> ();

// A named procedure type is a function pointer type.
Transform :: #type (int) -> int;

inc :: (v: int) -> int {
    return v + 1;
}

dbl :: (v: int) -> int {
    return v * 2;
}

plus :: (a: int, b: int) -> int {
    return a + b;
}

times :: (left: int, right: int) -> int {
    return left * right;
}

touch :: (value: *int) {
    value.* += 1;
}

// Identity: procedures with one signature share one type; defaults are not part of it.
with_default :: (a: int, b := 5) -> int {
    return a + b;
}

without_default :: (a: int, b: int) -> int {
    return a * b;
}

// Polymorphic and plain procedures of one shape fit one procedure type.
generic_inc :: (v: $T) -> T {
    return v + 1;
}

// A returned procedure is checked against the expected number of arguments.
choose :: (first: bool) -> Transform {
    return ifx first then inc else dbl;
}

// An inlined procedure is still a value that can be called.
inlined :: inline (v: int) -> int {
    return v + 100;
}

// `#type_info_procedures_are_void_pointers` makes each procedure entry of the struct's type info a
// void pointer; the plain struct keeps the procedure types.
Plain_Hooks :: struct {
    run: (int) -> int;
}

Opaque_Hooks :: struct #type_info_procedures_are_void_pointers {
    run: (int) -> int;
}

main :: () {
    // The return type is part of a procedure type.
    #assert (#type (int) -> int) != (#type (int) -> float);
    #assert (#type (int) -> int) == (#type (x: int) -> int);

    // Syntax: names are optional, and the missing result list means `-> ()`.
    #assert type_of(touch) == (value: *int) -> void;
    #assert type_of(touch) == #type (*int);
    #assert type_of(plus) == (int, int) -> int;
    #assert Short_Form == Long_Form;

    // Named procedure types.
    tr: Transform = inc;

    assert(tr(1) == 2, "a named type holds a procedure");
    #assert Transform == (int) -> int;
    cb: Callback = touch;
    n := 1;

    cb(*n);
    assert(n == 2, "a callback type with a named pointer argument");

    // Identity.
    #assert type_of(plus) == type_of(times);
    #assert type_of(with_default) == type_of(without_default);
    #assert type_of(plus) == Binary;
    fns: [2] Binary = .[plus, times];

    assert(fns[0](3, 4) == 7 && fns[1](3, 4) == 12, "procedures of one type assigned to one array");
    fns[0] = times;
    assert(fns[0](3, 4) == 12 && type_of(fns[0]) == Binary, "assignment keeps the type");
    gi: (int) -> int = generic_inc;

    assert(gi(1) == 2, "a polymorphic procedure fits a plain procedure type");

    // Procedure values: a value can be passed around, called and compared.
    assert(choose(true)(10) == 11 && choose(false)(10) == 20, "a returned procedure");
    iv: Transform = inlined;

    assert(iv(1) == 101, "an inline procedure called through a value");
    raw: *void = cast(*void) inc;

    assert(cast(Transform) raw == inc, "a procedure value is a plain code address");

    // Type information records the argument and result types.
    info := cast(*Type_Info_Procedure) type_info(Binary);

    assert(info.type == .PROCEDURE, "the info is a procedure info");
    assert(info.argument_types.count == 2 && info.argument_types[0] == type_info(int), "argument types");
    assert(info.return_types.count == 1 && info.return_types[0] == type_info(int), "result types");

    // Void-pointer procedure entries.
    assert(type_info(Plain_Hooks).members[0].type.type == .PROCEDURE, "procedure entries keep their type");
    assert(type_info(Opaque_Hooks).members[0].type.type == .POINTER, "entries become pointers");
    assert(type_info(Opaque_Hooks).members[0].name == "run", "names stay");

    print("ok\n");
}
