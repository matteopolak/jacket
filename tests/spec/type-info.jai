// Conformance for docs/spec/types/type-info.md.
#import "Basic";
#import "Compiler";

Shade :: enum u8 {
    DARK;
    MID;
    LIGHT;
}

Point3 :: struct {
    px: float;
    py: float;
    label: string;
}

Base :: struct {
    a: int;
}

Derived :: struct {
    using #as base: Base;
    b: float; @tagged
}

Same :: struct {
    a: int;
}

Twin :: struct {
    a: int;
}

Alias :: Base;
Count :: #type,distinct s64;
Ratio :: #type,isa float;
Meters :: #type,distinct float64;

Box :: struct(Item: Type, N: int) {
    slots: [N] Item;
}

Poly :: struct(T: Type) {
    v: T;
}

Noted :: struct @persist @v2 {
    x: int;
}

Flow_Updater :: struct {
    mode: Shade = .MID;
    ratio := 0.5;
}

Reflected :: struct {
    mode: type_of(Flow_Updater.mode) = .LIGHT;
    value: int;
}

// Size and diagnostics: `#type_info_none` drops the members' type info; `#type_info_no_size_complaint` is accepted.
Hidden_Members :: struct #type_info_none {
    secret := 1;
}

Large_Info :: struct #type_info_no_size_complaint {
    first := 1;
    second: [4] int;
}

// Availability: whatever works at run time works at compile time.
check_at_compile_time :: () {
    assert(type_info(Point3).members.count == 3 && type_info(Point3).name == "Point3", "type info at compile time");
}

#run check_at_compile_time();

only_in_table :: struct {
    q: u16;
}

half :: (f: float) -> float {
    return f / 2;
}

last_of :: (array: [] $T) -> type_of(array[0]) {
    return array[array.count - 1];
}

main :: () {
    // Type info records: one per type, so equal types share a pointer.
    a := type_info(Point3);
    b := type_info(Point3);

    assert(a != null && a == b, "one record per type");
    assert(type_info(int) == type_info(s64), "equal types share a record");
    assert(type_info(Same) != type_info(Twin), "distinct types have distinct records");
    t: Type = Point3;

    assert(cast(*Type_Info) t == cast(*Type_Info) a, "a type value is its record");

    // The tag identifies the general category; plain types have only the tag.
    assert(type_info(bool).type == .BOOL && type_info(bool).runtime_size == 1, "plain record for bool");
    assert(type_info(void).type == .VOID, "void");
    assert(type_info(Type).type == .TYPE, "type");

    // Tags of the general categories.
    assert(type_info(Base).type == .STRUCT && type_info([3] int).type == .ARRAY, "struct and array tags");
    assert(type_info(u16).type == .INTEGER && type_info(Shade).type == .ENUM, "integer and enum tags");

    // Contents: runtime size and members.
    assert(type_info(s32).type == .INTEGER && type_info(s32).signed, "integer signedness");
    assert(!type_info(u8).signed, "unsigned integer");
    assert(type_info(float32).type == .FLOAT && type_info(float32).runtime_size == 4, "float size");
    assert(type_info(string).type == .STRING, "string");
    assert(a.name == "Point3" && a.runtime_size == 24 && a.members.count == 3, "struct record");
    assert(a.members[0].name == "px" && a.members[0].offset_in_bytes == 0 && a.members[0].type.type == .FLOAT, "member px");
    assert(a.members[1].name == "py" && a.members[1].offset_in_bytes == 4, "member py");
    assert(a.members[2].name == "label" && a.members[2].offset_in_bytes == 8 && a.members[2].type == type_info(string), "member label");
    proc := type_info(#type (int, bool) -> float);

    assert(proc.type == .PROCEDURE && proc.argument_types.count == 2 && proc.return_types.count == 1, "procedure record refers to its argument types");
    assert(proc.argument_types[0] == type_info(int) && proc.return_types[0] == type_info(float), "argument and return records");

    // The type_info operator gives the narrowest subtype.
    assert(type_info(*u16).pointer_to == cast(*Type_Info) type_info(u16), "pointer record");
    assert(type_info(*int).type == .POINTER && type_info([4] int).type == .ARRAY, "tags");
    assert(type_info([3] u8).array_count == 3 && type_info([3] u8).element_type == cast(*Type_Info) type_info(u8), "array record");
    e := type_info(Shade);

    assert(e.names.count == 3 && e.names[0] == "DARK" && e.names[2] == "LIGHT" && e.values[1] == 1, "enum record");
    assert(type_info(Meters).type == .VARIANT && type_info(Meters).variant_of == cast(*Type_Info) type_info(float64), "a distinct type is a variant");
    header: *Type_Info = type_info(Point3);

    assert(header.type == .STRUCT && header.runtime_size == size_of(Point3), "a struct record converts to the general record");
    named := type_info(Alias);

    assert(named == type_info(Base) && named.name == "Base", "named types");

    // Casts to Type_Info.
    ti := Point3.(*Type_Info);

    assert(ti.type == .STRUCT && ti == cast(*Type_Info) a, "a constant type cast to a pointer to Type_Info");
    struct_info := cast(*Type_Info_Struct) ti;

    assert(struct_info.members.count == 3, "cast to a substruct");

    // type_of yields the type of a value, and a declaration can use it.
    d: Derived;

    assert(type_of(d) == Derived && type_of(half) == #type (float) -> float, "type_of");
    assert(last_of(int.[1, 2, 3]) == 3 && last_of(string.["a", "b"]) == "b", "type_of in a return type");
    r: Reflected;

    assert(r.mode == .LIGHT && type_of(r.mode) == Shade, "type_of in a field declaration");
    value_info := cast(*Type_Info_Struct) type_info(type_of(r));

    assert(value_info.name == "Reflected" && value_info.members.count == 2, "the type info of a value goes through its type");

    // Reflection: members, polymorph parameters, notes, using flags.
    m := type_info(Derived).members;

    assert(m.count == 2 && m[0].name == "base" && m[1].name == "b", "member names");
    assert(m[0].offset_in_bytes == 0 && m[1].offset_in_bytes == 8 && m[1].type == type_info(float), "member offsets and types");
    assert((m[0].flags & .USING) != 0 && (m[0].flags & .AS) != 0 && (m[1].flags & .USING) == 0, "member flags");
    assert(m[1].notes.count == 1 && m[1].notes[0] == "tagged", "member notes");
    sn := type_info(Noted).notes;

    assert(sn.count == 2 && sn[0] == "persist" && sn[1] == "v2", "struct notes");
    box := type_info(Box(u8, 5));

    assert(box.specified_parameters.count == 2 && box.specified_parameters[0].name == "Item", "polymorph parameters");
    assert(box.polymorph_source_struct != null && box.polymorph_source_struct.name == "Box", "polymorph source");
    assert(type_info(Poly(int)) == type_info(Poly(s64)) && type_info(Poly(int)) != type_info(Poly(u8)), "instances share one record");

    // Runtime type info: the type table lists the program's records, late ones included.
    found := false;
    for get_type_table() if it == cast(*Type_Info) type_info(only_in_table) found = true;

    assert(found, "the type table contains a used struct");
    late := false;
    for get_runtime_info().type_table if it == cast(*Type_Info) type_info(Box(u8, 5)) late = true;

    assert(late, "the type table contains a polymorph instance");

    // Size and diagnostics.
    hidden: Hidden_Members;

    assert(type_info(Hidden_Members).members.count == 0 && hidden.secret == 1, "#type_info_none removes the members' type info");
    assert(type_info(Large_Info).members.count == 2, "#type_info_no_size_complaint keeps the members");

    // No new types at run time; values of any carry their record.
    value: Any = 5;

    assert(value.type == type_info(int) && value.type.type == .INTEGER, "any carries a record");

    // Type values are first-class.
    types: [2] Type = .[int, float];

    assert(tprint("% %", types[0], types[1]) == "s64 float32", "printing type values");
    assert([4] int == [4] s64 && [] u8 != [] s8 && *Derived == type_of(*d), "structural types are interned");
    assert(Alias == Base && Count != s64 && size_of(Count) == 8, "aliases and distinct types");
    rr: Ratio = 3;

    assert(half(rr) == 1.5, "isa converts implicitly to its base");
    assert(size_of(Type) == 8 && size_of(Any) == 16, "sizes of Type and Any");

    print("ok\n");
}
