#import "Basic";

// `Soa(T, N)`: `N` values of the struct `T`, stored as one array per member ("structure of arrays") instead of one array of structs.
//
// The layout helps when a loop touches one member of many elements. Each stored member is an ordinary array
// named like the member (`soa.x[i]`), and `for` walks whole `T` values. The extent is fixed at compile time,
// the storage lives in the value itself (no allocation) and starts zeroed. Constant, imported and overlapping
// members of `T` are not stored. The members of an unnamed struct or union inside `T` are stored under their own
// names; of those that share bytes only the first is. No stored member may be called `T` or `N`, which name the
// parameters of `Soa`.
//
// ```jai
// Particle :: struct {
//     x: float;
//     y: float;
// }
//
// particles: Soa(Particle, 3);
// particles.x[1] = 2;
// particles.y[1] = 5;
// assert(particles.y[1] == 5 && particles.x[0] == 0);
//
// total := 0.0;
// for particles total += it.x + it.y;
// assert(total == 7);
// ```
// Sources: [@farzher/clipman, src/modules/my_lru_cache.jai:2]
Soa :: struct(T: Type, N: s64) #modify {
    info := cast(*Type_Info) T;

    if info.type != .STRUCT || N < 0 return false, "Soa requires a struct and nonnegative extent";

    return !takes_parameter_name(cast(*Type_Info_Struct) info), "Soa cannot store a member named T or N: those name its parameters";
} {
    #insert #run make_fields(T);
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
        value := load(array.*, index);

        `it_index := index;

        #if (flags & .POINTER) != 0 {
            defer store(array, index, value);
            `it := *value;
            #insert body;
        } else {
            `it := value;
            #insert body;
        }
    }
}

#scope_file

// Returns a copy of element `i`. Fails an assert when `i` is out of range.
load :: (soa: $S/Soa, i: int) -> S.T {
    assert(i >= 0 && i < S.N);
    result: S.T;
    #insert #run make_access(S.T, false);
    return result;
}

// Stores `value` as element `index`. Fails an assert when `index` is out of range.
store :: (array: *$S/Soa, index: int, value: S.T) {
    assert(index >= 0 && index < S.N);
    #insert #run make_access(S.T, true);
}

stored :: (member: Type_Info_Struct_Member) -> bool {
    return (member.flags & (.CONSTANT | .IMPORTED | .OVERLAY)) == 0;
}

// Adds the members of `info`, which starts `base` bytes into the element, to `list`. An unnamed struct or union
// stands for its own members.
list_members :: (info: *Type_Info_Struct, base: s64, list: *[..] Type_Info_Struct_Member) {
    for info.members {
        if !stored(it) continue;

        member := it;
        member.offset_in_bytes += xx base;

        if !member.name && member.type.type == .STRUCT {
            list_members(cast(*Type_Info_Struct) member.type, member.offset_in_bytes, list);
        } else {
            array_add(list, member);
        }
    }
}

takes_parameter_name :: (info: *Type_Info_Struct) -> bool {
    members: [..] Type_Info_Struct_Member;

    defer array_free(members);

    list_members(info, 0, *members);

    for members if it.name == "T" || it.name == "N" return true;

    return false;
}

// Whether no member before `members[index]` takes any of its bytes.
selected :: (members: [] Type_Info_Struct_Member, index: s64) -> bool {
    member := members[index];

    assert(member.type.runtime_size >= 0 && member.offset_in_bytes >= 0);
    start := member.offset_in_bytes;
    end := start + member.type.runtime_size;

    for previous: 0..index - 1 {
        other := members[previous];
        if start < other.offset_in_bytes + other.type.runtime_size && other.offset_in_bytes < end return false;
    }

    return true;
}

make_fields :: ($T: Type) -> string {
    info := cast(*Type_Info_Struct) type_info(T);
    builder: String_Builder;

    defer free_buffers(*builder);

    members: [..] Type_Info_Struct_Member;

    defer array_free(members);

    list_members(info, 0, *members);

    for member, index: members if selected(members, index) {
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

    members: [..] Type_Info_Struct_Member;

    defer array_free(members);

    list_members(info, 0, *members);

    for member, index: members if selected(members, index) {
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
