// Records that an attribute aligns as a whole.
//
// Such an attribute raises a record's alignment without changing how the Arm calling conventions place an argument of
// it, which follows the members' alignments. `struct #align N` says the same in Jai.

#scope_module

// Whether `cur`, a record with these `children`, has an alignment that only an attribute on the
// record itself gives it.
gm_aligned_as_a_whole :: (cur: CXCursor, children: [] CXCursor) -> bool {
    alignment := clang_Type_getAlignOf(clang_getCursorType(cur));
    attributed := false;
    packed := false;

    for child: children if child.kind == .PackedAttr packed = true;

    for child: children {
        if child.kind == .AlignedAttr {
            attributed = true;
            continue;
        }

        // A member, or an anonymous record that is one, gives the record its alignment in C too.
        anonymous := (child.kind == .StructDecl || child.kind == .UnionDecl) && clang_Cursor_isAnonymous(child) != 0;

        if child.kind != .FieldDecl && !anonymous continue;
        // Packing takes a member's alignment away.
        if !packed && clang_Type_getAlignOf(clang_getCursorType(child)) >= alignment return false;
        if child.kind != .FieldDecl continue;

        parts := native_children(child);

        defer array_free(parts);

        for part: parts if part.kind == .AlignedAttr return false;
    }

    return attributed;
}
