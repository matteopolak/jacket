// Ours: the shape helpers read no members from a type that is not a struct, such as the `void` an
// untyped literal arrives as.
#load "../module.jai";

no_members_from_a_type_without_any :: () {
    assert(struct_members(void).count == 0, "void");
    assert(struct_members(s32).count == 0, "s32");
    assert(struct_members(Vec3).count >= 3, "Vec3");
}

shape_helpers_on_a_type_without_members :: () {
    assert(lane_count(void) == 0, "lane count of void");
    assert(element_of(void) == void, "element of void");
    assert(shape_vector(void) == void, "shape vector of void");
    assert(placement_size(void) == 0, "placement size of void");
    assert(placement_element(void) == void, "placement element of void");
}

main :: () {
    no_members_from_a_type_without_any();
    shape_helpers_on_a_type_without_members();
}

//= exit 0
