// Records that the output cannot pass by value as C does on Arm.
//
// An `aligned` attribute on a whole record raises its alignment without changing how the Arm calling
// conventions place an argument of it, which follows the members' alignments. The Jai struct carries
// the alignment as `#align` on a member, so a call places it as an over-aligned member would: in an
// even register pair and an aligned stack slot.

#scope_module

// Whether `cur`, a record with these `children`, has an alignment that only an attribute on the
// record itself gives it.
gm_aligned_as_a_whole :: (cur: CXCursor, children: [] CXCursor) -> bool {
    alignment := clang_Type_getAlignOf(clang_getCursorType(cur));
    attributed := false;

    for child: children {
        if child.kind == .AlignedAttr {
            attributed = true;
            continue;
        }

        // A member, or an anonymous record that is one, gives the record its alignment in C too.
        anonymous := (child.kind == .StructDecl || child.kind == .UnionDecl) && clang_Cursor_isAnonymous(child) != 0;

        if child.kind != .FieldDecl && !anonymous continue;
        if clang_Type_getAlignOf(clang_getCursorType(child)) >= alignment return false;
        if child.kind != .FieldDecl continue;

        parts := native_children(child);

        defer array_free(parts);

        for part: parts if part.kind == .AlignedAttr return false;
    }

    return attributed;
}

// Names each by-value argument a call would place differently from C, in `declaration` and everything printed
// inside it: functions and methods, and the callback types of typedefs, members and arguments, which C calls
// into Jai with.
gm_report_arm_alignment :: (generator: *Generator, declaration: *Declaration) {
    options := cast(*Generate_Bindings_Options) context._bindings_generator_options;

    if !options return;

    triple := gm_lifecycle_target(options.*);
    target: Arm_Target;
    target.session = gm_current_session();
    target.arm64 = begins_with(triple, "aarch64") || begins_with(triple, "arm64");

    if !target.arm64 && !begins_with(triple, "arm") && !begins_with(triple, "thumb") return;

    binding_walk_output(declaration, gm_report_declaration, *target);
}

#scope_file

Arm_Target :: struct {
    session: *Generator_Session.Session;
    arm64: bool;
}

gm_report_declaration :: (declaration: *Declaration, data: *void) -> bool {
    target := cast(*Arm_Target) data;

    if declaration.kind == .FUNCTION {
        function := cast(*Function) declaration;

        if function.type && function.type.type_of_function gm_report_signature(target, function.name, function.type.type_of_function);
    } else if declaration.kind == .DECLARATION || declaration.kind == .TYPEDEF {
        callback := gm_callback_type(declaration.type);

        if callback gm_report_signature(target, declaration.name, callback);
    }

    return true;
}

// The signature when `type` is a function type or a pointer to one. A type named by a typedef is reported at the
// typedef.
gm_callback_type :: (type: *CType) -> *Function_Type {
    while type && type.pointer_to type = type.pointer_to;

    return ifx type then type.type_of_function else null;
}

gm_report_signature :: (target: *Arm_Target, name: string, signature: *Function_Type) {
    for argument: signature.arguments {
        callback := gm_callback_type(argument.type);

        if callback {
            gm_report_signature(target, argument.name, callback);
            continue;
        }

        type := argument.type;

        while type && type.type_of_typedef type = type.type_of_typedef.type;

        if !type || type.pointer_to || type.array_element_type || !type.type_of_struct continue;

        record := type.type_of_struct;

        if !array_find(target.session.aligned_as_a_whole, cast(*void) record) continue;

        // AArch64 looks at 16-byte alignment and passes a record over 16 bytes by reference;
        // 32-bit Arm looks at 8-byte alignment.
        if target.arm64 {
            if type.alignment < 16 || type.size > 16 continue;
        } else if type.alignment < 8 {
            continue;
        }

        log("Bindings_Generator: warning: `%` takes `%` by value, which an attribute on the whole record aligns to %. The Jai struct is aligned through a member, so on % a call can place it in other registers or stack slots than C uses; pass it by pointer through C code\n",
            name, record.name, type.alignment, ifx target.arm64 then "arm64" else "arm");
    }
}
