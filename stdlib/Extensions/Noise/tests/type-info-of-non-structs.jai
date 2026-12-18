// Ours: the vector checks read no members from a type that is not a struct, such as the `void` an
// untyped literal arrives as, and refuse it.
#load "../module.jai";

no_members_from_a_type_without_any :: () {
    assert(struct_members(void).count == 0, "void");
    assert(struct_members(s32).count == 0, "s32");
    assert(struct_members(Vec3).count >= 3, "Vec3");
}

vector_checks_refuse_a_type_without_lanes :: () {
    ok := vector_is_float32(void, 2, 4);

    assert(!ok, "void is no float32 vector");
    ok = elements_are_integers(void);
    assert(!ok, "void has no integer elements");
    ok = vector_is_2d_or_3d(void);
    assert(!ok, "void is no 2D or 3D vector");
    ok = vector_is_float32(Vec3, 2, 4);
    assert(ok, "Vec3");
}

main :: () {
    no_members_from_a_type_without_any();
    vector_checks_refuse_a_type_without_lanes();
}

//= exit 0
