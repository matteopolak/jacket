// Ours: the helpers that read a type's members give none for a type that is not a struct, such as the
// `void` an untyped literal arrives as.
#load "../module.jai";

no_members_from_a_type_without_any :: () {
    assert(struct_members(void).count == 0, "void");
    assert(struct_members(s32).count == 0, "s32");
    assert(struct_members(*u8).count == 0, "pointer");
    assert(struct_members(Vec3).count >= 3, "Vec3");
}

lane_counts_of_a_type_without_lanes :: () {
    assert(lane_count(void) == 0, "void");
    assert(lane_count(float32) == 0, "float32");
    assert(lane_count(Vec3) == 3, "Vec3");
    assert(element_of(void) == void, "element of void");
    assert(matrix_size(void) == 0, "matrix size of void");
    assert(affine_size(void) == 0, "affine size of void");
    assert(matrix_element(void) == void, "matrix element of void");
    assert(!is_vector_type(void), "void is no vector");
    assert(!is_matrix_type(void), "void is no matrix");
}

main :: () {
    no_members_from_a_type_without_any();
    lane_counts_of_a_type_without_lanes();
}

//= exit 0
