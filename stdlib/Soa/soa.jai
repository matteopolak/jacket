#import "Basic";

// `Soa(T, N)`: `N` values of the struct `T`, stored as one array per member ("structure of arrays") instead of one array of structs.
//
// The layout helps when a loop touches one member of many elements. Elements are read as whole `T` values
// with `soa[i]` (a copy) and written with `soa[i] = value`; an index outside `0..N-1` fails an assert. The
// extent is fixed at compile time, the storage lives in the value itself (no allocation) and starts zeroed.
// Constant, imported and overlapping members of `T` are not stored: reading gives them their default value.
//
// ```jai
// Particle :: struct {
//     x: float;
//     y: float;
// }
//
// particles: Soa(Particle, 3);
// particles[1] = .{ 2, 5 };
// assert(particles[1].y == 5 && particles[0].x == 0);
//
// particles.x[2] = 9; // a member is an ordinary array
// assert(particles[2].x == 9);
// ```
// Sources: [@farzher/clipman, src/modules/my_lru_cache.jai:2]
Soa :: struct(T: Type, N: s64) #modify {
    return (cast(*Type_Info) T).type == .STRUCT && N >= 0, "Soa requires a struct and nonnegative extent";
} {
    #insert #run make_fields(T);
}

// Returns a copy of element `i`. Fails an assert when `i` is out of range.
operator [] :: (soa: $S/Soa, i: int) -> S.T {
    assert(i >= 0 && i < S.N);
    result: S.T;
    #insert #run make_access(S.T, false);
    return result;
}

// Stores `value` as element `index`. Fails an assert when `index` is out of range.
operator []= :: (array: *$S/Soa, index: int, value: S.T) {
    assert(index >= 0 && index < S.N);
    #insert #run make_access(S.T, true);
}

// Lets a `Soa` be used in a `for` loop over its `N` elements; `it` is a copy of the element and `it_index` its index.
//
// With `for *`, `it` points to a temporary copy that is stored back into the array after each pass of the body,
// so changes through it stick, but it is not a pointer into the arrays and must not be kept. Reverse
// iteration is not supported.
//
// ```jai
// Pair :: struct {
//     a: int;
//     b: int;
// }
//
// values: Soa(Pair, 2);
// for *pair, index: values pair.a = index + 10;
// total := 0;
// for pair: values total += pair.a;
// assert(total == 21);
// ```
// Sources: [@jblow-stream-2020-12-03-programming-compiler-bugs-then-maybe-game, 4:11:44], [@jblow-stream-2020-01-08-evening-compiler-improvement, 2:25:50]
for_expansion :: (array: *$S/Soa, body: Code, flags: For_Flags) #expand {
    assert((flags & ~For_Flags.POINTER) == 0, "reverse Soa iteration is unsupported");

    for index: 0..S.N - 1 {
        value := array.*[index];

        `it_index := index;

        #if (flags & .POINTER) != 0 {
            defer array.*[index] = value;
            `it := *value;
            #insert body;
        } else {
            `it := value;
            #insert body;
        }
    }
}

// A small demonstration of writing and reading an element. It exists as a smoke test and is not part of the API.
example :: () {
    values: Soa(Example_Item, 2);
    values[0] = Example_Item.{ 17, 34 };
    item := values[0];
    assert(item.x + item.y == EXPECTED_ITEM_SUM);
}

#scope_file

EXPECTED_ITEM_SUM :: 51;

Example_Item :: struct {
    x: int;
    y: int;
}

stored :: (member: Type_Info_Struct_Member) -> bool {
    return (member.flags & (.CONSTANT | .IMPORTED | .OVERLAY)) == 0;
}

selected :: (info: *Type_Info_Struct, index: s64) -> bool {
    member := info.members[index];
    if !stored(member) return false;

    assert(member.type.runtime_size >= 0 && member.offset_in_bytes >= 0);
    start := member.offset_in_bytes;
    end := start + member.type.runtime_size;

    for previous: 0..index - 1 {
        other := info.members[previous];
        if !stored(other) continue;
        if start < other.offset_in_bytes + other.type.runtime_size && other.offset_in_bytes < end return false;
    }

    return true;
}

make_fields :: ($T: Type) -> string {
    info := cast(*Type_Info_Struct) type_info(T);
    builder: String_Builder;

    defer free_buffers(*builder);

    for member, index: info.members if selected(info, index) {
        append(*builder, member.name);
        append(*builder, ": [N] type_of(T.");
        append(*builder, member.name);
        append(*builder, ");\n");
    }

    return builder_to_string(*builder);
}

make_access :: ($T: Type, write: bool) -> string {
    info := cast(*Type_Info_Struct) type_info(T);
    builder: String_Builder;

    defer free_buffers(*builder);

    for member, index: info.members if selected(info, index) {
        if write {
            append(*builder, "array.");
            append(*builder, member.name);
            append(*builder, "[index] = value.");
            append(*builder, member.name);
            append(*builder, ";\n");
        } else {
            append(*builder, "result.");
            append(*builder, member.name);
            append(*builder, " = soa.");
            append(*builder, member.name);
            append(*builder, "[i];\n");
        }
    }

    return builder_to_string(*builder);
}
