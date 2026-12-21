// Ours: a `#type` with `$T` as the argument of a polymorphic struct names a shape, and its instance is shared
// A `#type` with `$T` passed as the argument of a polymorphic struct names a shape: `$T` stands for
// any type, and the instance is the same one every time the same shape is written.
Holder :: struct(Procedure_Type: Type) {
    id: s32;
}

Pointer_Shape :: Holder(#type (*$T));

#assert type_info(Holder(#type (*s32))).polymorph_source_struct == type_info(Pointer_Shape).polymorph_source_struct;

check :: () -> s32 {
    other: Holder(#type (*$T));
    if type_of(other) != Pointer_Shape return 1;

    concrete: Holder(#type (*s32));
    if type_of(concrete) == Pointer_Shape return 2;

    return 0;
}
