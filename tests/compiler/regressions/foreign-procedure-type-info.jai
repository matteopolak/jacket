// A struct's type info lists the procedures it declares by name and type. A foreign one has no
// address there, so a program that reads the type info of a struct whose foreign procedure the
// library does not define (a C++ constructor that is inline in the header, say) still links.
#import "Basic";

libc :: #system_library "libc";

Vec :: struct {
    x: float32;
    y: float32;
    Constructor :: (this: *Vec) -> void #cpp_method #foreign libc "_ZN3VecC1Ev";
    declared_elsewhere :: (a: s32) -> s32 #c_call #foreign libc "jaic_symbol_no_library_defines";
}

main :: () {
    info := cast(*Type_Info_Struct) type_info(Vec);
    found := 0;

    for info.members if it.flags & .CONSTANT {
        if it.name == "Constructor" || it.name == "declared_elsewhere" found += 1;
    }

    print("% members, % foreign procedures\n", info.members.count, found);
    assert(found == 2);
}
// Ours: how jaic lists a struct's foreign procedures in type info and links without them
