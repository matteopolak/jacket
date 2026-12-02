// Describing a struct evaluates its constants. Code that a constant runs then reads the
// struct's own `Type_Info`, which already lists its fields, and the finished descriptor keeps
// them.
#import "Basic";

Plain :: struct {
    x: float;
    y: float;
    FIELDS :: #run field_count(Plain);
}

Generic :: struct(T: Type) {
    x: T;
    y: T;
    z: T;
    ONE :: #run first_set(Generic(T));
}

field_count :: (V: Type) -> int {
    return (cast(*Type_Info_Struct) V).runtime_size;
}

// The `#modify` reads the descriptor of the struct whose constant calls it.
first_set :: ($V: Type) -> V #modify {
    info := cast(*Type_Info_Struct) V;
    return info.runtime_size == 12, "the fields are not described yet";
} {
    result: V;
    result.x = 1;
    return result;
}

main :: () {
    // Asking for the descriptors first makes describing them run the constants.
    plain := type_info(Plain);
    generic := type_info(Generic(float));

    print("% % %\n", plain.runtime_size, plain.members.count, Plain.FIELDS);
    print("% % %\n", generic.runtime_size, generic.members.count, Generic(float).ONE.x);

    assert(plain.runtime_size == 8 && plain.members.count >= 2 && Plain.FIELDS == 8);
    assert(generic.runtime_size == 12 && generic.members.count >= 3 && Generic(float).ONE.x == 1);
}
