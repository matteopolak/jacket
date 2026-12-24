// Conformance for docs/spec/structs/struct-layout.md.
#import "Basic";

// Field order: members stay in declaration order; padding goes between them.
Ordered :: struct {
    a: u8;
    b: s64;
    c: u16;
    d: u8;
}

// Padding is C-style: a later small field fits in padding left by an earlier one.
Filled :: struct {
    a: u8;
    b: u16;
    c: u8;
}

Small_Pack :: struct {
    a: bool;
    b: bool;
    c: u8;
}

// Compiler directives control padding and alignment.
Tight :: struct #no_padding {
    a: s64;
    b: u8;
}

Gapped :: struct #no_padding {
    a: bool;
    b: bool;
    c: s32;
    d: u8;
}

Squeezed :: struct #no_padding {
    a: u8;
    b: s64 #align 1;
}

Aligned :: struct {
    a: u8 #align 16;
    b: s32;
}

// Placement: a placed member overlaps the storage that starts at an earlier member.
Placed :: struct {
    head: s32;
    mid: s32;
    #overlay(head) both: s64;
    #overlay(mid) top: s32;
}

Matrix :: struct {
    _11, _12, _13: float;
    _21, _22, _23: float;
    _31, _32, _33: float;
    #overlay(_11) floats: [9] float;
}

// `#align` on a whole struct or union raises its alignment and rounds its size up.
Whole :: struct #align 16 {
    a: s64;
    b: s32;
}

Whole_Union :: union #align 32 {
    a: s64;
    b: [3] u8;
}

Sized :: struct(ALIGNMENT: int) #align ALIGNMENT {
    x: u8;
}

Typed :: struct(T: Type) #align size_of(T) {
    x: T;
}

Unreported :: struct #type_info_none #align 16 #type_info_no_size_complaint {
    x: u8;
}

Holder :: struct {
    head: u8;
    whole: Whole;
    spread: union #align 64 {
        z: u8;
    };
}

Padless :: struct #align 8 #no_padding {
    a: s64;
    b: s64;
}

Overlaid :: struct #align 16 {
    a: s64;
    #overlay(a) b: s32;
}

whole_global: [3] Whole;

member_address :: (base: *$T, member: *$M) -> s64 {
    return cast(s64) (cast(*u8) member - cast(*u8) base);
}

// A member below its type's alignment, through `#align N` or `#no_padding`.
Low :: struct {
    a: u8;
    d: float64 #align 1;
} #no_padding
Odd :: struct {
    d: float64;
    tail: u8;
} #no_padding
Pair :: struct {
    n: s64;
    x: float64;
}

Holds_Pair :: struct {
    a: u8;
    pair: Pair #align 1;
}

under_aligned_members :: () {
    p: Low;
    p.d = 2.5;
    p.d += 1;
    assert(p.d == 3.5, "read and write below the type's alignment");

    odd: [3] Odd;
    odd[1].d = 4.5;
    assert(odd[1].d == 4.5, "an element of a #no_padding array");

    h := Holds_Pair.{ 1, .{ 7, 1.25 } };

    assert(h.pair.n == 7 && h.pair.x == 1.25, "members of a member");

    boxed: Any = h.pair.x;

    assert(cast(u64) boxed.value_pointer % 8 == 0 && boxed.value_pointer.(*float64).* == 1.25, "an Any points at an aligned copy");
    whole: Any = h.pair;

    assert(cast(u64) whole.value_pointer % 8 == 0 && whole.value_pointer.(*Pair).n == 7, "so does an Any of a struct member");
}

main :: () {
    under_aligned_members();
    // Field order and padding.
    info := type_info(Ordered);

    assert(info.members[0].offset_in_bytes == 0 && info.members[1].offset_in_bytes == 8, "padding before an aligned member");
    assert(info.members[2].offset_in_bytes == 16 && info.members[3].offset_in_bytes == 18, "declared order is memory order");
    assert(size_of(Ordered) == 24, "size is rounded to the alignment of the largest member");

    // Padding is C-style.
    fi := type_info(Filled);

    assert(fi.members[1].offset_in_bytes == 2 && fi.members[2].offset_in_bytes == 4 && size_of(Filled) == 6, "C-style padding");

    // #no_padding and #align.
    assert(size_of(Tight) == 9, "#no_padding drops the trailing padding");
    assert(type_info(Gapped).members[2].offset_in_bytes == 4 && size_of(Gapped) == 9, "#no_padding keeps members aligned");
    assert(type_info(Squeezed).members[1].offset_in_bytes == 1 && size_of(Squeezed) == 9, "#align 1 packs a member");
    assert(size_of(Aligned) == 16 && type_info(Aligned).members[1].offset_in_bytes == 4, "#align raises the alignment and so the rounded size");

    // `#align` on the struct.
    assert(size_of(Whole) == 16 && align_of(Whole) == 16 && type_info(Whole).alignment == 16, "a struct aligned as a whole");
    assert(size_of(Whole_Union) == 32 && align_of(Whole_Union) == 32, "a union aligned as a whole");
    assert(size_of(Sized(32)) == 32 && align_of(Sized(4)) == 4, "the alignment can be a parameter");
    assert(align_of(Typed([4] u32)) == 16 && align_of(Typed(u16)) == 2, "the alignment can come from a type parameter");
    assert(size_of(Unreported) == 16 && align_of(Unreported) == 16, "beside other header directives");
    assert(size_of([3] Whole) == 48 && size_of([3] Sized(32)) == 96, "arrays step by the rounded size");

    array := NewArray(3, Sized(64));

    defer array_free(array);

    assert(cast(u64) array.data % 64 == 0, "an array's storage is aligned");

    assert(offset_of(Holder, "whole") == 16 && offset_of(Holder, "spread") == 64, "members of such a type are placed at it");
    assert(size_of(Padless) == 16 && align_of(Padless) == 8, "#no_padding with a size that is a multiple already");
    assert(size_of(Overlaid) == 16 && align_of(Overlaid) == 16, "#overlay shares storage inside an aligned struct");

    local: [3] Whole;
    for *local assert(cast(u64) it % 16 == 0, "a local is aligned");
    for *whole_global assert(cast(u64) it % 16 == 0, "a global is aligned");

    heap := New(Whole);

    defer free(heap);

    assert(cast(u64) heap % 16 == 0, "allocated storage is aligned");

    // Size is the members plus padding.
    assert(size_of(Small_Pack) == 3, "smaller members are not packed into bits");
    assert(size_of(u8) == 1 && size_of(u16) == 2 && size_of(s32) == 4 && size_of(float64) == 8 && size_of(*u8) == 8, "scalar sizes are fixed");

    // Placement.
    p: Placed;
    p.head = 0x11223344;
    assert((p.both & 0xffffffff) == 0x11223344, "an overlaid member shares storage with its target");
    p.top = 7;
    assert(p.mid == 7, "second view of the same storage");
    pi := type_info(Placed);

    assert(pi.members[2].offset_in_bytes == pi.members[0].offset_in_bytes, "placed at the offset of its target");
    assert(pi.members[3].offset_in_bytes == pi.members[1].offset_in_bytes, "placed at another member");

    m: Matrix;
    m._11 = 1;
    m._21 = 4;
    m._33 = 9;
    assert(m.floats[0] == 1 && m.floats[3] == 4 && m.floats[8] == 9 && size_of(Matrix) == 36, "a placed array views the matrix");

    // The offsets of struct fields match the offsets that type info reports.
    o: Ordered;

    assert(member_address(*o, *o.b) == info.members[1].offset_in_bytes, "field address matches type info b");
    assert(member_address(*o, *o.c) == info.members[2].offset_in_bytes, "field address matches type info c");
    assert(member_address(*o, *o.d) == info.members[3].offset_in_bytes, "field address matches type info d");

    print("ok\n");
}
