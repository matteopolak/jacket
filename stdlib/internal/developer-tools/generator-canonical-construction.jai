#scope_module
#import "Basic";
GM_FS :: #import "File_Utilities";

gm_construction_error :: (message: string) {
    log_error("Bindings_Generator: %\n", message);
    session := context._bindings_generator_session;
    if !session return;

    if session.model_errors == 0xffffffffffffffff {
        session.failed = true;
        return;
    }

    session.model_errors += 1;
}

gm_input_error :: (message: string) {
    if context._bindings_generator_session context._bindings_generator_session.failed = true;
    // A logger can reenter public construction; fatal state must already be
    // visible before it runs, including while canonical cleanup is iterating.
    log_error("Bindings_Generator: %\n", message);
}

gm_native_text :: (native: CXString) -> string {
    defer clang_disposeString(native);
    session := gm_current_session();
    if !session return "";
    return Generator_Session.copy_text(session, to_string(clang_getCString(native)));
}

// The symbol of a function, method, constructor or destructor, as the library that defines it writes it. A member of a
// template has none.
gm_symbol_name :: (cur: CXCursor) -> string {
    name := gm_native_text(clang_Cursor_getMangling(cur));
    if !name return name;

    if gm_itanium_abi() {
        // That is the constructor of a whole object. Compilers write only the one of a base for a class no program can
        // make an object of, and Clang for a constructor or destructor a header defines: with no virtual base, which
        // the generator refuses, the two do the same.
        constructor := cur.kind == .Constructor;
        in_header := (constructor || cur.kind == .Destructor) && clang_Cursor_isFunctionInlined(cur) != 0;

        if !in_header && (!constructor || !clang_CXXRecord_isAbstract(clang_getCursorSemanticParent(cur))) return name;
    } else {
        // For Microsoft's ABI that is the function that also destroys virtual bases. Compilers write it only for classes
        // that have some, which the generator refuses.
        if cur.kind != .Destructor return name;
    }

    // The first name of the set is the one of a base, and the destructor's own.
    names := clang_Cursor_getCXXManglings(cur);
    if !names return name;

    defer clang_disposeStringSet(names);
    if !names.Count return name;

    return Generator_Session.copy_text(gm_current_session(), to_string(clang_getCString(names.Strings[0])));
}

gm_cursor_name :: (cur: CXCursor) -> string {
    text := get_name_for_cursor(cur);
    defer free(text);
    return Generator_Session.copy_text(gm_current_session(), text);
}

// Whether `file` is inside an Apple SDK: a folder above it holds `SDKSettings.json`, as the root of each one does.
gm_in_apple_sdk :: (file: CXFile) -> bool {
    generator := gp_current_generator();
    if !generator || !file return false;

    known, inside := GM_Table.table_find(*generator.apple_sdk_files, file);
    if known return inside;

    native := clang_getFileName(file);

    defer clang_disposeString(native);
    path := to_string(clang_getCString(native));

    for < byte, index: path {
        if byte != #char "/" && byte != #char "\\" continue;

        if GM_FS.file_exists(tprint("%/SDKSettings.json", slice(path, 0, index))) {
            inside = true;
            break;
        }
    }

    GM_Table.table_add(*generator.apple_sdk_files, file, inside);

    return inside;
}

// Whether the comments of `file` are left out of the output: see `keep_apple_sdk_comments`.
gm_comments_left_out :: (file: CXFile) -> bool {
    options := gp_current_options();
    return options && !options.keep_apple_sdk_comments && gm_in_apple_sdk(file);
}

// The comment libclang attaches to `cur`, as the header has it, or an empty text when it has none or the header's
// comments are left out. The caller disposes of it.
gm_raw_comment :: (cur: CXCursor) -> CXString {
    range := clang_Cursor_getCommentRange(cur);

    if clang_Range_isNull(range) == 0 {
        file: CXFile;
        clang_getExpansionLocation(clang_getRangeStart(range), *file, null, null, null);
        if gm_comments_left_out(file) return .{};
    }

    return clang_Cursor_getRawCommentText(cur);
}

gm_comment_source_location :: (cur: CXCursor, declaration: Location) -> Location {
    result: Location;
    range := clang_Cursor_getCommentRange(cur);

    if clang_Range_isNull(range) != 0 return result;

    clang_getExpansionLocation(clang_getRangeStart(range), *result.file, *result.line, *result.column, null);
    if result.line >= declaration.line return .{};

    return result;
}

// Whether `byte` is white space of a header.
gm_comment_space :: (byte: u8) -> bool {
    return byte == #char " " || byte == #char "\t" || byte == #char "\r" || byte == #char "\n";
}

// The comment of the macro at `cur`, read from its header: the comment that follows the macro on its line, else the
// one that ends right before the macro's line and starts its own, as a block or as lines of `//`. A libclang that does
// not attach comments to macros, as the one in Xcode does not, gives none; the order is that of one that does, so the
// output does not depend on which libclang generated it. `offset` is where the comment starts.
gm_macro_source_comment :: (cur: CXCursor) -> text: string, file: CXFile, offset: u32 {
    generator := gm_active_generator();
    if !generator || !generator.translation_unit return "", null, 0;

    extent := clang_getCursorExtent(cur);
    file, end_file: CXFile;
    start, end: u32;

    clang_getExpansionLocation(clang_getRangeStart(extent), *file, null, null, *start);
    clang_getExpansionLocation(clang_getRangeEnd(extent), *end_file, null, null, *end);
    size: u64;
    data := clang_getFileContents(generator.translation_unit, file, *size);

    if !data || file != end_file || start > end || end > size return "", null, 0;

    source: string = .{ cast(s64) size, data };
    line_start := cast(s64) start;

    while line_start > 0 && source[line_start - 1] != #char "\n" line_start -= 1;

    index := cast(s64) end;

    while index < source.count && (source[index] == #char " " || source[index] == #char "\t") index += 1;

    if index + 1 < source.count && source[index] == #char "/" {
        finish := index + 2;

        if source[index + 1] == #char "*" {
            while finish + 1 < source.count && !(source[finish] == #char "*" && source[finish + 1] == #char "/") finish += 1;
            if finish + 1 < source.count return gm_text_slice(source, index, finish + 2 - index), file, cast(u32) index;
        } else if source[index + 1] == #char "/" {
            while finish < source.count && source[finish] != #char "\n" finish += 1;

            return gm_text_slice(source, index, finish - index), file, cast(u32) index;
        }
    }

    stop := line_start;

    while stop > 0 && gm_comment_space(source[stop - 1]) stop -= 1;

    if stop >= 4 && source[stop - 2] == #char "*" && source[stop - 1] == #char "/" {
        open := stop - 3;

        while open >= 1 && !(source[open - 1] == #char "/" && source[open] == #char "*") open -= 1;

        if open >= 1 {
            first := open - 1;
            begin := first;

            while begin > 0 && (source[begin - 1] == #char " " || source[begin - 1] == #char "\t") begin -= 1;
            if begin == 0 || source[begin - 1] == #char "\n" return gm_text_slice(source, first, stop - first), file, cast(u32) first;
        }
    }

    first := -1;
    last := stop;

    while stop > 0 {
        begin := stop;

        while begin > 0 && source[begin - 1] != #char "\n" begin -= 1;
        while begin < stop && (source[begin] == #char " " || source[begin] == #char "\t") begin += 1;
        if begin + 1 >= stop || source[begin] != #char "/" || source[begin + 1] != #char "/" break;

        first = begin;
        stop = begin;

        while stop > 0 && (source[stop - 1] == #char " " || source[stop - 1] == #char "\t") stop -= 1;
        if stop == 0 break;

        stop -= 1;
        if stop > 0 && source[stop - 1] == #char "\r" stop -= 1;
        while stop > 0 && (source[stop - 1] == #char " " || source[stop - 1] == #char "\t") stop -= 1;
    }

    if first >= 0 return gm_text_slice(source, first, last - first), file, cast(u32) first;

    return "", null, 0;
}

// The `count` bytes of `text` from `from`.
gm_text_slice :: (text: string, from: s64, count: s64) -> string {
    return .{ count, text.data + from };
}

// The comment beside the macro at `cur` in its header, for a libclang that gives a macro no comment of its own.
gm_fill_macro_source_comment :: (comment: *Notes.Note, cur: CXCursor, location: Location) {
    session := gm_current_session();
    if !session return;

    text, file, offset := gm_macro_source_comment(cur);
    text = trim(text);

    if !text || gm_comments_left_out(file) return;

    comment.text = Generator_Session.copy_text(session, text);
    generator := gm_active_generator();
    beginning: Location;

    clang_getExpansionLocation(clang_getLocationForOffset(generator.translation_unit, file, offset), *beginning.file, *beginning.line, *beginning.column, null);
    if beginning.line < location.line comment.location = beginning;
}

gm_fill_native_comment :: (comment: *Notes.Note, cur: CXCursor, location: Location) {
    native := gm_raw_comment(cur);

    defer clang_disposeString(native);
    text := trim(to_string(clang_getCString(native)));

    if !text {
        if cur.kind == .MacroDefinition gm_fill_macro_source_comment(comment, cur, location);
        return;
    }

    session := gm_current_session();
    if !session return;

    comment.text = Generator_Session.copy_text(session, text);
    before := gm_comment_source_location(cur, location);
    if before.line != 0 comment.location = before;
}

// Whether `source[at]` is white space.
gm_is_space_byte :: (source: string, at: s64) -> bool {
    return at < source.count && (source[at] == #char " " || source[at] == #char "\t" || source[at] == #char "\n" || source[at] == #char "\r");
}

// libclang attaches no comment to a parameter, so the comment after one (`int v /**< [in] the value */`, or `///<` after
// its comma) is read from the source: `/**<` and `/*!<` up to `*/`, or the lines that start with `///<` or `//!<`.
gm_fill_parameter_comment :: (comment: *Notes.Note, cur: CXCursor) {
    if comment.text.count return;

    session := gm_current_session();
    generator := gp_current_generator();

    if !session || !generator || !generator.translation_unit return;

    file: CXFile;
    offset: u32;

    clang_getSpellingLocation(clang_getRangeEnd(clang_getCursorExtent(cur)), *file, null, null, *offset);
    if !file || gm_comments_left_out(file) return;

    size: u64;
    data := clang_getFileContents(generator.translation_unit, file, *size);

    if !data || offset >= size return;

    source := string.{ cast(s64) size, data };
    at := cast(s64) offset;

    while gm_is_space_byte(source, at) at += 1;

    if at < source.count && source[at] == #char "," {
        at += 1;
        while gm_is_space_byte(source, at) at += 1;
    }

    rest := slice(source, at, source.count - at);

    if begins_with(rest, "/**<") || begins_with(rest, "/*!<") {
        close := find_index_from_left(rest, "*/");
        if close < 0 return;

        comment.text = Generator_Session.copy_text(session, slice(rest, 0, close + 2));

        return;
    }

    if !begins_with(rest, "///<") && !begins_with(rest, "//!<") return;

    marker := slice(rest, 0, 4);
    lines: [..] string;
    lines.allocator = temp;

    while begins_with(rest, marker) {
        end := find_index_from_left(rest, #char "\n");
        if end < 0 end = rest.count;

        array_add(*lines, trim_right(slice(rest, 0, end), "\r"));
        rest = trim_left(slice(rest, end, rest.count - end));
    }

    comment.text = Generator_Session.copy_text(session, join(..lines, separator = "\n"));
}

gm_scope_index :: (session: *Generator_Session.Session, declaration: *Declaration) -> int {
    for state, index: session.scope_states if state.declaration == declaration return index;
    return -1;
}

// Language-linkage blocks add no scope of their own, so their members belong to
// the enclosing namespace.
gm_append_unlinked_children :: (result: *[..] CXCursor, cur: CXCursor, depth: int) {
    children := native_children(cur);

    defer array_free(children);

    for child: children {
        if (child.kind == .LinkageSpec || child.kind == .UnexposedDecl) && depth < 128 gm_append_unlinked_children(result, child, depth + 1);
        else array_add(result, child);
    }
}

gm_namespace_children :: (cur: CXCursor, depth := 0) -> [..] CXCursor {
    result: [..] CXCursor;

    if depth > 128 {
        gm_construction_error("namespace nesting exceeds supported construction depth");
        return result;
    }

    parent := clang_getCursorSemanticParent(cur);
    while parent.kind == .LinkageSpec || parent.kind == .UnexposedDecl parent = clang_getCursorSemanticParent(parent);

    siblings: [..] CXCursor;

    if parent.kind == .Namespace siblings = gm_namespace_children(parent, depth + 1);
    else gm_append_unlinked_children(*siblings, parent, 0);

    defer array_free(siblings);
    canonical := clang_getCanonicalCursor(cur);

    for sibling: siblings {
        if sibling.kind != .Namespace || clang_equalCursors(clang_getCanonicalCursor(sibling), canonical) == 0 continue;
        gm_append_unlinked_children(*result, sibling, 0);
    }

    return result;
}

gm_append_scope_member :: (session: *Generator_Session.Session, members: *[..] *Declaration, declaration: *Declaration) {
    if array_find(members.*, declaration) return;

    if declaration.kind == .FUNCTION {
        for other: members.* {
            if !other || other.kind != .FUNCTION || gm_name(other) != gm_name(declaration) continue;
            if functions_are_equivalent(cast(*Function) other, cast(*Function) declaration) declaration.decl_flags |= .OMIT_FROM_OUTPUT;
        }
    }

    Generator_Session.append_owned(session, members, declaration);
}

// Whether the record or enum at `cur` is written without a tag, as in `typedef struct { ... } Name;`. A libclang that names
// such a record after its typedef reports it as not anonymous, so the source decides: the keyword is followed, past any
// attributes, by `{` (or `:` for an enum's underlying type) and not by a name.
gm_declared_without_tag :: (cur: CXCursor) -> bool {
    unit := clang_Cursor_getTranslationUnit(cur);
    if !unit return false;

    tokens: *CXToken;
    count: u32;

    clang_tokenize(unit, clang_getCursorExtent(cur), *tokens, *count);
    defer if tokens clang_disposeTokens(unit, tokens, count);

    if !tokens || count == 0 return false;

    depth := 0;
    after_keyword := false;

    for index: 0..cast(int) count - 1 {
        spelling := clang_getTokenSpelling(unit, tokens[index]);

        text := to_string(clang_getCString(spelling));
        verdict := 0;

        if text == "(" || text == "[" depth += 1;
        else if text == ")" || text == "]" depth -= 1;
        else if depth == 0 {
            if !after_keyword {
                if text == "struct" || text == "union" || text == "enum" after_keyword = true;
                else verdict = -1;
            } else if text == "{" || text == ":" verdict = 1;
            else if text != "class" && text != "struct" && text != "__attribute__" && text != "__declspec" && text != "alignas" && text != "_Alignas" verdict = -1;
        }

        clang_disposeString(spelling);
        if verdict != 0 return verdict > 0;
    }

    return false;
}

gm_prepare_typedef :: (alias: *Typedef, cur: CXCursor) {
    underlying := gm_underlying(alias.type);
    if !underlying return;

    nominal: *Declaration;
    if underlying.type_of_struct nominal = cast(*Declaration) underlying.type_of_struct;
    if underlying.type_of_enum nominal = cast(*Declaration) underlying.type_of_enum;

    if !nominal {
        // A record that only a pointer or array typedef names has no name of its own: it takes one from the typedef.
        element := underlying;
        while element && (element.pointer_to || element.array_element_type) element = gm_underlying(ifx element.pointer_to then element.pointer_to else element.array_element_type);

        record: *Declaration;
        if element && element.type_of_struct record = cast(*Declaration) element.type_of_struct;
        if element && element.type_of_enum record = cast(*Declaration) element.type_of_enum;

        if record && !record.name {
            record.name = Generator_Session.copy_text(gm_current_session(), tprint("_%", alias.name));
            record.output_name = Generator_Session.copy_text(gm_current_session(), tprint("_%", alias.output_name));
        }
    }

    if nominal {
        native := clang_getTypeDeclaration(clang_getTypedefDeclUnderlyingType(cur));
        if !nominal.name || clang_Cursor_isAnonymous(native) != 0 || gm_declared_without_tag(native) {
            nominal.name = Generator_Session.copy_text(gm_current_session(), alias.name);
            nominal.output_name = Generator_Session.copy_text(gm_current_session(), alias.output_name);
            alias.decl_flags |= .OMIT_FROM_OUTPUT;
            return;
        }

        // An alias spelled like its tag is omitted only if it still prints as the
        // tag after user visitors run (see omit_unnecessary_typedefs_and_macros),
        // so a renamed tag keeps its original spelling available as an alias.
    }

    if !should_unwrap_typedef(alias.name) return;

    // Pointer/array/function descriptors have no independent represented name.
    named := nominal != null || underlying.hardcoded_jai_string.count > 0;

    if !underlying.pointer_to && !underlying.array_element_type && !underlying.type_of_function {
        if underlying.number_flags != 0 || underlying.size == 16 || (underlying.flags & (.VOID | .BOOL)) != 0 named = true;
    }

    if !named return;

    generator := gm_active_generator();
    if !generator return;

    GM_Table.table_add(*generator.unwrapped_typedefs, alias.name, alias);
}

gm_cpp_base :: (record: *Struct, cur: CXCursor) -> bool {
    generator := gm_active_generator();
    if !generator return false;

    canonical := clang_getCanonicalCursor(cur);
    found, existing := GM_Table.table_find(*generator.declarations_by_cursor, canonical);

    if found {
        if existing && existing.parent == cast(*Declaration) record return true;
        gm_construction_error("base cursor belongs to another canonical declaration");
        return false;
    }

    if clang_isVirtualBase(cur) != 0 {
        gm_construction_error("virtual base layout needs shared inheritance metadata integration");
        return false;
    }

    type := gm_build_type(clang_getCursorType(cur), cur, true, 0);
    underlying := gm_underlying(type);

    if !underlying || !underlying.type_of_struct {
        gm_construction_error("base specifier requires a represented record type");
        return false;
    }

    session := gm_current_session();
    if !session return false;

    base := Generator_Session.new_owned(session, Declaration);
    base.kind = .DECLARATION;
    base.name = Generator_Session.copy_text(session, underlying.type_of_struct.name);
    base.output_name = Generator_Session.copy_text(session, gm_name(cast(*Declaration) underlying.type_of_struct));
    base.type = type;
    base.parent = cast(*Declaration) record;
    base.decl_flags = .QUALIFIER_USING;
    fill_location(*base.location, cur);
    access := clang_getCXXAccessSpecifier(cur);
    if access == .CXXPrivate base.decl_flags |= .PRIVATE;
    if access == .CXXProtected base.decl_flags |= .PROTECTED;

    Generator_Session.append_owned(session, *record.parents, base);
    GM_Table.table_add(*generator.declarations_by_cursor, canonical, base);
    underlying.type_of_struct.flags |= .MAY_HAVE_SUBCLASS;

    return true;
}

// An Objective-C type parameter such as `T` in `@interface Box<T>`: libclang reports it as its own type kind, or as a
// typedef whose declaration is the parameter, depending on its version.
gm_is_objc_type_param :: (native: CXType) -> bool {
    if native.kind == .ObjCTypeParam return true;
    if native.kind != .Typedef return false;

    return clang_getTypeDeclaration(native).kind == .TemplateTypeParameter;
}

gm_public_type :: (native: CXType, cur: CXCursor, accurate: bool, argument_index: int, substitute_children: [] CXCursor) -> *CType {
    if substitute_children.count < 0 || (substitute_children.count > 0 && !substitute_children.data) {
        gm_input_error("malformed type-construction child view");
        return null;
    }

    if gm_is_objc_type_param(native) return gm_objc_parameter_type(native, cur, accurate, argument_index, substitute_children);

    if (native.kind == .Elaborated || native.kind == .Unexposed) && substitute_children.count > 0 && !accurate {
        result := gm_elaborated_type(native, substitute_children, cur);
        return result;
    }

    return gm_build_type(native, cur, accurate, 0, substitute_children, !accurate);
}

gm_scalar_slot :: (generator: *Generator, native: CXType) -> **CType {
    kind := native.kind;
    if kind == .Void return *generator.type_def_void;
    if kind == .Bool return *generator.type_def_bool;
    if kind == .Char_S || kind == .Char_U return *generator.type_def_char;

    size := clang_Type_getSizeOf(native);
    signed := kind == .SChar || kind == .Short || kind == .Int || kind == .Long || kind == .LongLong || kind == .Int128;
    unsigned := kind == .UChar || kind == .UShort || kind == .UInt || kind == .ULong || kind == .ULongLong || kind == .UInt128 || kind == .Char16 || kind == .Char32;

    if kind == .WChar signed = true;

    if kind == .Float || kind == .Double || kind == .LongDouble {
        if size == 4 return *generator.type_def_float32;
        if size == 8 return *generator.type_def_float64;
        return null;
    }

    if !signed && !unsigned return null;
    if size == 1 return ifx signed then *generator.type_def_s8 else *generator.type_def_u8;
    if size == 2 return ifx signed then *generator.type_def_s16 else *generator.type_def_u16;
    if size == 4 return ifx signed then *generator.type_def_s32 else *generator.type_def_u32;
    if size == 8 return ifx signed then *generator.type_def_s64 else *generator.type_def_u64;
    if size == 16 return ifx signed then *generator.type_def_s128 else *generator.type_def_u128;

    return null;
}

gm_apply_qualifiers :: (base: *CType, native: CXType) -> *CType {
    if !base return null;

    qualifiers: CType.Flags;
    if clang_isConstQualifiedType(native) != 0 qualifiers |= .CONST;
    if clang_isVolatileQualifiedType(native) != 0 qualifiers |= .VOLATILE;
    if !qualifiers return base;

    session := gm_current_session();
    if !session return null;

    result := Generator_Session.new_owned(session, CType);
    // Copy descriptor scalars/nominal references only, never a mutable child array.
    result.pointer_to = base.pointer_to;
    result.type_of_enum = base.type_of_enum;
    result.type_of_typedef = base.type_of_typedef;
    result.type_of_struct = base.type_of_struct;
    result.type_of_declaration = base.type_of_declaration;
    result.type_of_function = base.type_of_function;
    result.array_element_type = base.array_element_type;
    result.array_element_count = base.array_element_count;
    result.array_element_count_expression = base.array_element_count_expression;
    result.hardcoded_jai_string = Generator_Session.copy_text(session, base.hardcoded_jai_string);
    result.size = base.size;
    result.alignment = base.alignment;
    result.number_flags = base.number_flags;
    result.flags = (base.flags & ~CType.Flags.SHARED) | qualifiers;
    result.comment = Generator_Session.copy_text(session, base.comment);

    for argument: base.template_instantiation_params {
        copy := gm_clone_template_expression(argument);
        if !copy return null;
        Generator_Session.append_owned(session, *result.template_instantiation_params, copy);
    }

    return result;
}

gm_build_type :: (native: CXType, cur: CXCursor, accurate: bool, depth: int, supplied: [] CXCursor = .[], use_supplied := false, array_dimension := 0) -> *CType { // jailint: allow(cognitive_complexity)
    session := gm_current_session();
    if !session return null;

    generator := gm_active_generator();
    if !generator return null;
    if session.failed return null;

    if depth > 128 {
        gm_construction_error("native type graph exceeds supported construction depth");
        return null;
    }

    slot := gm_scalar_slot(generator, native);
    if slot {
        if !slot.* {
            result := Generator_Session.new_owned(session, CType);
            result.size = clang_Type_getSizeOf(native);
            result.alignment = clang_Type_getAlignOf(native);
            result.flags = .SHARED;
            if native.kind == .Int128 result.hardcoded_jai_string = Generator_Session.copy_text(session, "S128");
            if native.kind == .UInt128 result.hardcoded_jai_string = Generator_Session.copy_text(session, "U128");

            if native.kind == .Void result.flags |= .VOID;
            else if native.kind == .Bool result.flags |= .BOOL;
            else {
                if result.size == 1 result.number_flags |= ._8BIT;
                if result.size == 2 result.number_flags |= ._16BIT;
                if result.size == 4 result.number_flags |= ._32BIT;
                if result.size == 8 result.number_flags |= ._64BIT;
                if native.kind == .WChar || native.kind == .SChar || native.kind == .Short || native.kind == .Int || native.kind == .Long || native.kind == .LongLong || native.kind == .Int128 result.number_flags |= .SIGNED;
                if native.kind == .Float || native.kind == .Double || native.kind == .LongDouble result.number_flags |= .FLOAT;
                if native.kind == .Char_S || native.kind == .Char_U result.number_flags |= .CHAR;
            }

            slot.* = result;
        }

        if native.kind == .Int128 || native.kind == .UInt128 generator.int128_was_referenced = true;

        return gm_apply_qualifiers(slot.*, native);
    }

    // A typedef of a system header's vector, such as `__m128`, stands for the vector; another keeps its name.
    canonical_vector := clang_getCanonicalType(native);
    if canonical_vector.kind == .Vector || canonical_vector.kind == .ExtVector {
        named := native.kind == .Elaborated || (native.kind == .Typedef && clang_Location_isInSystemHeader(clang_getCursorLocation(clang_getTypeDeclaration(native))) == 0);
        if !named return gm_vector_type(native, canonical_vector, cur, depth);
    }

    if native.kind == .NullPtr {
        if !generator.type_def_void {
            generator.type_def_void = Generator_Session.new_owned(session, CType);
            generator.type_def_void.flags = .VOID | .SHARED;
            generator.type_def_void.size = 0;
            generator.type_def_void.alignment = 1;
        }

        result := Generator_Session.new_owned(session, CType);
        result.pointer_to = generator.type_def_void;
        result.size = clang_Type_getSizeOf(native);
        result.alignment = clang_Type_getAlignOf(native);

        return gm_apply_qualifiers(result, native);
    }

    if native.kind == .ObjCId return gm_named_canonical_type(*generator.type_def_objc_id, "id");
    if native.kind == .ObjCClass return gm_named_canonical_type(*generator.type_def_objc_class, "Class");
    if native.kind == .ObjCSel return gm_named_canonical_type(*generator.type_def_objc_selector, "SEL");
    if native.kind == .BlockPointer return gm_opaque_block_type();

    if native.kind == .ObjCInterface {
        record := gm_objc_interface(clang_getTypeDeclaration(native), true);
        if !record return null;
        return gm_apply_qualifiers(record.type, native);
    }

    if gm_is_objc_type_param(native) return gm_objc_parameter_type(native, cur, !use_supplied, 0, supplied);

    // A protocol qualifier or type arguments, as in `id<Protocol>` or `NSArray<NSString *>`, do not change the layout:
    // the type is the one they qualify.
    if native.kind == .ObjCObject {
        base := clang_Type_getObjCObjectBaseType(native);

        if base.kind != .Invalid && base.kind != .ObjCObject return gm_build_type(base, cur, accurate, depth + 1, supplied, use_supplied, array_dimension);
    }

    if native.kind == .ObjCObjectPointer {
        spelling := clang_getTypeSpelling(native);
        pointee_native := clang_getPointeeType(native);
        is_id := to_string(clang_getCString(spelling)) == "id" || (pointee_native.kind == .ObjCObject && clang_Type_getObjCObjectBaseType(pointee_native).kind == .ObjCId);

        clang_disposeString(spelling);

        // `id<Protocol>` is a pointer to the protocol; `id` is left when it names none or several.
        if is_id && pointee_native.kind == .ObjCObject && clang_Type_getNumObjCProtocolRefs(pointee_native) == 1 {
            protocol := gm_objc_interface(clang_Type_getObjCProtocolDecl(pointee_native, 0), true);

            if protocol {
                result := Generator_Session.new_owned(session, CType);
                result.pointer_to = protocol.type;
                result.size = clang_Type_getSizeOf(native);
                result.alignment = clang_Type_getAlignOf(native);

                return gm_apply_qualifiers(result, native);
            }
        }

        if is_id return gm_named_canonical_type(*generator.type_def_objc_id, "id");

        pointee := gm_build_type(clang_getPointeeType(native), cur, accurate, depth + 1, supplied, use_supplied, array_dimension);
        if !pointee return null;

        result := Generator_Session.new_owned(session, CType);
        result.pointer_to = pointee;
        result.size = clang_Type_getSizeOf(native);
        result.alignment = clang_Type_getAlignOf(native);

        return gm_apply_qualifiers(result, native);
    }

    // The type of a builtin function's `size_t`, which is written with no declaration of its own.
    if native.kind == .PredefinedSugar return gm_build_type(clang_getCanonicalType(native), cur, accurate, depth + 1, supplied, use_supplied, array_dimension);

    if native.kind == .Elaborated {
        named := clang_Type_getNamedType(native);
        return gm_apply_qualifiers(gm_build_type(named, cur, accurate, depth + 1, supplied, use_supplied, array_dimension), native);
    }

    if native.kind == .Unexposed {
        owned: [..] CXCursor;

        defer array_free(owned);
        children := supplied;

        if !use_supplied {
            owned = native_children(cur);
            children = owned;
        }

        dependent := gm_dependent_type(native, children);
        if dependent return dependent;

        errors_before := session.model_errors;
        application := gm_recover_template_type(native, children, cur, depth);

        if application return application;
        if session.model_errors != errors_before return null;

        canonical := clang_getCanonicalType(native);
        if canonical.kind != native.kind || clang_equalTypes(canonical, native) == 0 return gm_build_type(canonical, cur, accurate, depth + 1, supplied, use_supplied, array_dimension);
    }

    // `instancetype` stands for the class the method belongs to; it is written as `id`.
    if native.kind == .Typedef {
        spelling := clang_getTypeSpelling(native);
        is_instancetype := to_string(clang_getCString(spelling)) == "instancetype";

        clang_disposeString(spelling);
        if is_instancetype return gm_named_canonical_type(*generator.type_def_objc_id, "id");
    }

    if native.kind == .Record || native.kind == .Enum || native.kind == .Typedef {
        declaration_cur := clang_getTypeDeclaration(native);

        if native.kind == .Record {
            template_cur := clang_getSpecializedCursorTemplate(declaration_cur);
            if clang_Cursor_isNull(template_cur) == 0 return gm_template_instance(native, declaration_cur, template_cur, cur, depth, supplied, use_supplied);
        }

        // The C++ library's namespace is not written, so what it names a number or a pointer is that type here, and one
        // of its enumerations is its integer.
        if (native.kind == .Typedef || native.kind == .Enum) && gm_in_cpp_library(declaration_cur) {
            canonical := clang_getCanonicalType(native);
            if canonical.kind == .Enum canonical = clang_getEnumDeclIntegerType(clang_getTypeDeclaration(canonical));
            if canonical.kind != .Record return gm_apply_qualifiers(gm_build_type(canonical, cur, accurate, depth + 1, supplied, use_supplied, array_dimension), native);
        }

        declaration := gm_build_declaration(declaration_cur, clang_getCursorSemanticParent(declaration_cur), false, true);

        if !declaration return null;
        if native.kind == .Record return gm_apply_qualifiers(declaration.type, native);

        if native.kind == .Typedef {
            unwrapped, alias := GM_Table.table_find(*generator.unwrapped_typedefs, declaration.name);
            if unwrapped && cast(*Declaration) alias == declaration return gm_apply_qualifiers(declaration.type, native);
        }

        result := Generator_Session.new_owned(session, CType);
        result.size = clang_Type_getSizeOf(native);
        result.alignment = clang_Type_getAlignOf(native);

        if native.kind == .Enum {
            result.type_of_enum = cast(*Enum) declaration;
            if declaration.type result.number_flags = declaration.type.number_flags;
        } else result.type_of_typedef = cast(*Typedef) declaration;

        return gm_apply_qualifiers(result, native);
    }

    result := Generator_Session.new_owned(session, CType);
    result.size = clang_Type_getSizeOf(native);
    result.alignment = clang_Type_getAlignOf(native);

    if native.kind == .Pointer || native.kind == .LValueReference || native.kind == .RValueReference {
        pointee := gm_build_type(clang_getPointeeType(native), cur, false, depth + 1, supplied, use_supplied, array_dimension);
        if !pointee return null;

        result.pointer_to = pointee;
        if native.kind != .Pointer result.flags |= .REFERENCE;

        return gm_apply_qualifiers(result, native);
    }

    if native.kind == .ConstantArray || native.kind == .IncompleteArray || native.kind == .DependentSizedArray {
        result.array_element_type = gm_build_type(clang_getArrayElementType(native), cur, false, depth + 1, supplied, use_supplied, array_dimension + 1);
        result.array_element_count = clang_getArraySize(native);

        if native.kind == .DependentSizedArray {
            result.array_element_count_expression = gm_array_bound_expression(cur, array_dimension, supplied, use_supplied);
            if !result.array_element_count_expression return null;
        }

        if !result.array_element_type return null;

        return gm_apply_qualifiers(result, native);
    }

    if native.kind == .FunctionProto || native.kind == .FunctionNoProto {
        result.type_of_function = gm_build_function_type(cur, native, null, accurate, depth + 1, supplied, use_supplied, array_dimension);
        if !result.type_of_function return null;
        return result;
    }

    if native.kind == .LongDouble return gm_apply_qualifiers(gm_extended_float_storage(native), native);

    spelling := clang_getTypeSpelling(native);

    defer clang_disposeString(spelling);
    gm_construction_error(tprint("unsupported native model type: %", to_string(clang_getCString(spelling))));

    return null;
}

// The identifier a selector is written as: its parts joined with underscores, as in `setValue_forKey` for `setValue:forKey:`.
gm_objc_method_name :: (selector: string) -> string {
    result := copy_temporary_string(selector);

    if result.count && result[result.count - 1] == #char ":" result.count -= 1;
    for character, index: result if character == #char ":" result.data[index] = #char "_";

    return result;
}

gm_build_function_type :: (cur: CXCursor, native: CXType, function: *Function, accurate: bool, depth: int, supplied: [] CXCursor = .[], use_supplied := false, return_array_dimension := 0) -> *Function_Type {
    session := gm_current_session();
    if !session return null;

    objc := accurate && (cur.kind == .ObjCInstanceMethodDecl || cur.kind == .ObjCClassMethodDecl);
    result := Generator_Session.new_owned(session, Function_Type);
    return_native := ifx objc then clang_getCursorResultType(cur) else clang_getResultType(native);

    if gm_refuses_signature(cur, native, return_native, objc) return null;

    result.return_type = gm_build_type(return_native, cur, true, depth + 1, supplied, use_supplied, return_array_dimension);
    if !result.return_type return null;

    native_count := ifx accurate then clang_Cursor_getNumArguments(cur) else -1;
    count := ifx objc then native_count else clang_getNumArgTypes(native);

    if native.kind == .FunctionNoProto && native_count >= 0 count = native_count;
    if count < 0 count = 0;

    cpp := accurate && (cur.kind == .CXXMethod || cur.kind == .Constructor || cur.kind == .Destructor);
    if cpp && clang_CXXMethod_isStatic(cur) == 0 {
        parent := clang_getCursorSemanticParent(cur);
        parent_type: *CType;
        generator := gm_active_generator();

        if !generator return null;

        found, declaration := GM_Table.table_find(*generator.declarations_by_cursor, clang_getCanonicalCursor(parent));
        if found && declaration.kind == .STRUCT parent_type = declaration.type;
        else parent_type = gm_build_type(clang_getCursorType(parent), parent, false, depth + 1);

        if !parent_type return null;

        pointer := Generator_Session.new_owned(session, CType);
        pointer.pointer_to = parent_type;
        pointer.size = gm_pointer_size();
        pointer.alignment = pointer.size;
        if cur.kind == .CXXMethod && clang_CXXMethod_isConst(cur) != 0 pointer.flags |= .CONST;

        receiver := Generator_Session.new_owned(session, Declaration);
        receiver.kind = .DECLARATION;
        receiver.name = Generator_Session.copy_text(session, "this");
        receiver.output_name = Generator_Session.copy_text(session, receiver.name);
        receiver.type = pointer;
        receiver.parent = cast(*Declaration) function;
        Generator_Session.append_owned(session, *result.arguments, receiver);
    }

    // An instance method of an Objective-C class is sent to its receiver, which is the first argument. The method of a
    // category or protocol is received as an untyped object. A class method has none: it is sent to the class by name.
    if objc && cur.kind == .ObjCInstanceMethodDecl {
        parent := clang_getCursorSemanticParent(cur);
        generator := gm_active_generator();

        if !generator return null;

        receiver_type := generator.type_def_ptr_void;

        if parent.kind == .ObjCInterfaceDecl {
            found, declaration := GM_Table.table_find(*generator.declarations_by_cursor, clang_getCanonicalCursor(parent));
            if !found || declaration.kind != .STRUCT return null;

            pointer := Generator_Session.new_owned(session, CType);
            pointer.pointer_to = declaration.type;
            pointer.size = gm_pointer_size();
            pointer.alignment = pointer.size;
            receiver_type = pointer;
        }

        receiver := Generator_Session.new_owned(session, Declaration);
        receiver.kind = .DECLARATION;
        receiver.name = Generator_Session.copy_text(session, "self");
        receiver.output_name = Generator_Session.copy_text(session, receiver.name);
        receiver.type = receiver_type;
        receiver.parent = cast(*Declaration) function;
        Generator_Session.append_owned(session, *result.arguments, receiver);
    }

    fallback_children: [..] CXCursor;
    parameter_views: [..] CXCursor;

    defer array_free(fallback_children);
    defer array_free(parameter_views);
    parameter_views_match := false;

    if native_count != count && count > 0 {
        if use_supplied {
            for child: supplied array_add(*fallback_children, child);
        } else fallback_children = native_children(cur);

        for child: fallback_children if child.kind == .ParmDecl array_add(*parameter_views, child);

        parameter_views_match = parameter_views.count == count;
        if parameter_views_match {
            for parameter, i: parameter_views {
                if clang_equalTypes(clang_getCursorType(parameter), clang_getArgType(native, cast(u32) i)) == 0 parameter_views_match = false;
            }
        }
    }

    for i: 0..count - 1 {
        argument: *Declaration;

        if native_count == count {
            argument_cur := clang_Cursor_getArgument(cur, cast(u32) i);
            parent_flags: Declaration_Flags;
            // A standalone signature does not construct its absent owning function.
            argument_parent := ifx function then cur else clang_getNullCursor();

            argument, parent_flags = gm_build_variable(argument_cur, argument_parent, true, function);
            if function function.decl_flags |= parent_flags;
        } else if parameter_views_match {
            // Callback fields expose native parameter children even though the
            // enclosing field is not an accurate function-declaration cursor.
            // Keep each parameter's declarator/bound domain separate.
            parent_flags: Declaration_Flags;
            argument, parent_flags = gm_build_variable(parameter_views[i], clang_getNullCursor(), true, function);
            if function function.decl_flags |= parent_flags;
        } else {
            argument = Generator_Session.new_owned(session, Declaration);
            argument.kind = .DECLARATION;
            argument.name = Generator_Session.copy_text(session, tprint("unknown%", i));
            argument.output_name = Generator_Session.copy_text(session, argument.name);
            // No proven parameter view: source-dependent bounds must diagnose,
            // never accidentally borrow an enclosing field's dimension zero.
            argument.type = gm_build_type(clang_getArgType(native, cast(u32) i), clang_getNullCursor(), false, depth + 1, fallback_children, true);
        }

        if !argument || !argument.type return null;

        if !argument.name {
            argument.name = Generator_Session.copy_text(session, tprint("unknown%", i));
            argument.output_name = Generator_Session.copy_text(session, argument.name);
        }

        if function argument.parent = cast(*Declaration) function;

        Generator_Session.append_owned(session, *result.arguments, argument);
    }

    // libclang calls `f()` variadic.
    if native.kind != .FunctionNoProto && clang_isFunctionTypeVariadic(native) != 0 result.flags |= .VARIADIC;
    if accurate && gm_is_inline(cur) result.flags |= .INLINE;

    if accurate {
        if cur.kind == .CXXMethod result.flags |= .CPP_METHOD;
        if cur.kind == .Constructor result.flags |= .CPP_METHOD | .CONSTRUCTOR;
        if cur.kind == .Destructor result.flags |= .CPP_METHOD | .DESTRUCTOR;
        if cur.kind == .Constructor && clang_CXXConstructor_isCopyConstructor(cur) != 0 result.flags |= .COPY_CONSTRUCTOR;
        if cur.kind == .Constructor && clang_CXXConstructor_isMoveConstructor(cur) != 0 result.flags |= .MOVE_CONSTRUCTOR;
        if cur.kind == .ObjCInstanceMethodDecl result.flags |= .OBJC_METHOD;
        if cur.kind == .ObjCClassMethodDecl result.flags |= .OBJC_CLASS_METHOD;
    }

    return result;
}

// Whether a header defines the function inline, on its declaration or, as `inline int Shape::sides() { ... }`, apart from it.
gm_is_inline :: (cur: CXCursor) -> bool {
    return clang_Cursor_isFunctionInlined(cur) != 0 || clang_Cursor_isFunctionInlined(clang_getCursorDefinition(cur)) != 0;
}

gm_cursor_kind :: (cur: CXCursor) -> C_Kind {
    if cur.kind == .StructDecl || cur.kind == .UnionDecl || cur.kind == .ClassDecl || cur.kind == .ClassTemplate return .STRUCT;
    if cur.kind == .EnumDecl return .ENUM;
    if cur.kind == .TypedefDecl || cur.kind == .TypeAliasDecl return .TYPEDEF;
    if cur.kind == .Namespace return .NAMESPACE;
    if cur.kind == .FunctionDecl || cur.kind == .CXXMethod || cur.kind == .Constructor || cur.kind == .Destructor || cur.kind == .ObjCInstanceMethodDecl || cur.kind == .ObjCClassMethodDecl return .FUNCTION;
    if cur.kind == .VarDecl || cur.kind == .FieldDecl || cur.kind == .ParmDecl || cur.kind == .EnumConstantDecl return .DECLARATION;

    return .NONE;
}

gm_build_expected :: (cur: CXCursor, kind: C_Kind, type_only := false) -> *Declaration {
    if gm_cursor_kind(cur) != kind {
        gm_construction_error("cursor kind does not match requested model declaration");
        return null;
    }

    return gm_build_declaration(cur, clang_getCursorSemanticParent(cur), false, type_only);
}

gm_build_variable :: (cur: CXCursor, parent: CXCursor, is_argument: bool, function: *Function) -> *Declaration, Declaration_Flags {
    if gm_cursor_kind(cur) != .DECLARATION {
        gm_construction_error("variable construction needs a field, parameter or variable cursor");
        return null, 0;
    }

    declaration := gm_build_declaration(cur, parent, false);
    flags: Declaration_Flags;

    if declaration && is_argument gm_fill_parameter_comment(*declaration.comment, cur);

    if declaration && is_argument && function declaration.parent = cast(*Declaration) function;

    if declaration && is_argument && declaration.type {
        // C passes a union marked `transparent_union` as its first member, so the parameter takes that member's type.
        member := gm_transparent_union_member(clang_getCursorType(cur));
        if clang_Cursor_isNull(member) == 0 {
            passed := gm_build_type(clang_getCursorType(member), member, true, 0);
            if passed declaration.type = passed;
        }

        if declaration.type.array_element_type && !(declaration.type.flags & .VECTOR) {
            // `int pair[2]` keeps its length as a pointer to the array; with no length it points to its element.
            sized := declaration.type.array_element_count >= 0 && !declaration.type.array_element_count_expression;
            pointer := Generator_Session.new_owned(gm_current_session(), CType);
            pointer.pointer_to = ifx sized then declaration.type else declaration.type.array_element_type;
            if sized pointer.flags |= .INSERTED;

            pointer.size = gm_pointer_size();
            pointer.alignment = pointer.size;
            declaration.type = pointer;
        }

        type := declaration.type;
        if (type.flags & .REFERENCE) != 0 && type.pointer_to && (type.pointer_to.flags & .CONST) != 0 && (!function || (function.flags & .VIRTUAL) == 0) flags |= .NEEDS_ARGUMENT_WRAPPER;

        if type.pointer_to && declaration.expression && declaration.expression.kind == .STRUCT_LITERAL {
            flags |= .NEEDS_ARGUMENT_WRAPPER;
            declaration.decl_flags |= .POINTER_TO_VALUE;
        }
    }

    return declaration, flags;
}

// The first member of the union `native` names when the union is marked `transparent_union`, else the null cursor. The
// public libclang API has no query for the attribute; the union's printed declaration spells it.
gm_transparent_union_member :: (native: CXType) -> CXCursor {
    canonical := clang_getCanonicalType(native);
    if canonical.kind != .Record return clang_getNullCursor();

    record := clang_getTypeDeclaration(canonical);
    if record.kind != .UnionDecl || clang_Cursor_hasAttrs(record) == 0 return clang_getNullCursor();

    printed := clang_getCursorPrettyPrinted(record, null);

    defer clang_disposeString(printed);
    text := to_string(clang_getCString(printed));
    if !contains(text, "transparent_union") return clang_getNullCursor();

    children := native_children(record);

    defer array_free(children);
    for child: children if child.kind == .FieldDecl return child;

    return clang_getNullCursor();
}

gm_record_categories :: (record: *Struct, cur: CXCursor) {
    if cur.kind == .UnionDecl record.flags |= .IS_UNION;
    if clang_Cursor_isAnonymous(cur) != 0 record.flags |= .IS_ANON;
    if clang_CXXRecord_isAbstract(cur) != 0 record.flags |= .IS_ABSTRACT;

    if gm_restates_c_record(cur) return;

    children := native_children(cur);

    defer array_free(children);

    for child: children {
        if child.kind == .Constructor {
            record.flags |= .HAS_CONSTRUCTOR;
            if clang_CXXConstructor_isCopyConstructor(child) != 0 record.flags |= .HAS_COPY_CONSTRUCTOR;
            if clang_CXXConstructor_isMoveConstructor(child) != 0 record.flags |= .HAS_MOVE_CONSTRUCTOR;
        }

        if child.kind == .Destructor record.flags |= .HAS_DESTRUCTOR;
    }
}

// C has no nested tag scopes: a tag that a record only mentions (`const struct other *p;`) is a file-scope name.
// Definitions written inside a record stay members of it.
gm_c_file_scope_tag :: (cur: CXCursor, parent: CXCursor) -> bool {
    if cur.kind != .StructDecl && cur.kind != .UnionDecl && cur.kind != .EnumDecl return false;
    if parent.kind != .StructDecl && parent.kind != .UnionDecl return false;
    if clang_getCursorLanguage(cur) != .C || clang_isCursorDefinition(cur) != 0 return false;

    return clang_Cursor_isAnonymous(cur) == 0;
}

// Whether `cur` is in the C++ library's namespace, `std`, read from an ignored system header. `system_types_to_include`
// with `std` takes it for the headers' own.
gm_in_cpp_library :: (cur: CXCursor) -> bool {
    outermost := cur;
    scope := cur;

    while clang_Cursor_isNull(scope) == 0 && scope.kind != .TranslationUnit && clang_isInvalid(scope.kind) == 0 {
        if scope.kind == .Namespace outermost = scope;
        scope = clang_getCursorSemanticParent(scope);
    }

    if outermost.kind != .Namespace || gm_cursor_name(outermost) != "std" return false;

    options := gm_active_options();

    return options != null && gr_system_ignored(outermost, options);
}

gm_build_declaration :: (cur: CXCursor, parent: CXCursor, only_structs: bool, type_only := false) -> *Declaration { // jailint: allow(cognitive_complexity)
    cur := cur;
    session := gm_current_session();

    if !session return null;

    generator := gm_active_generator();
    if !generator return null;
    if session.failed return null;

    kind := gm_cursor_kind(cur);
    if only_structs && (kind == .FUNCTION || kind == .DECLARATION || kind == .MACRO_DEFINITION) return null;

    // The templates of an ignored system header are built when a declaration names an instance, and a C library that a
    // namespace stands for has none.
    is_template := cur.kind == .ClassTemplate || (kind == .STRUCT && clang_Cursor_isNull(clang_getSpecializedCursorTemplate(cur)) == 0);
    if is_template && (only_structs || gm_namespace_prefix(cur)) return null;
    if gm_namespace_prefix(cur) && gm_uses_template_instance(cur) return null;

    if kind == .STRUCT && clang_Cursor_isNull(clang_getSpecializedCursorTemplate(cur)) == 0 {
        log_error("Bindings_Generator: unsupported native record specialization\n");
        return null;
    }

    if cur.kind == .ClassTemplate && !gm_template_shape_supported(cur) return null;

    if kind == .NONE {
        if clang_isDeclaration(cur.kind) != 0 return null;
        gm_construction_error("unsupported native declaration kind in canonical model construction");
        return null;
    }

    canonical := clang_getCanonicalCursor(cur);
    found, existing := GM_Table.table_find(*generator.declarations_by_cursor, canonical);

    if found {
        if type_only return existing;
        if kind != .STRUCT && kind != .ENUM && kind != .NAMESPACE return existing;
        state := gm_scope_index(session, existing);
        if state < 0 || session.scope_states[state].stage == .FULL || session.scope_states[state].stage == .BUILDING return existing;
    }

    completed := false;

    c_file_scope_tag := gm_c_file_scope_tag(cur, parent);
    definition := clang_getCursorDefinition(cur);

    if (kind == .STRUCT || kind == .ENUM) && clang_Cursor_isNull(definition) == 0 cur = definition;

    declaration: *Declaration;
    enum_alias: *Declaration;

    if found declaration = existing;
    else if kind == .STRUCT declaration = cast(*Declaration) Generator_Session.new_owned(session, Struct);
    else if kind == .ENUM declaration = cast(*Declaration) Generator_Session.new_owned(session, Enum);
    else if kind == .TYPEDEF declaration = cast(*Declaration) Generator_Session.new_owned(session, Typedef);
    else if kind == .FUNCTION declaration = cast(*Declaration) Generator_Session.new_owned(session, Function);
    else if kind == .NAMESPACE declaration = cast(*Declaration) Generator_Session.new_owned(session, Namespace);
    else declaration = Generator_Session.new_owned(session, Declaration);

    defer if !completed gm_reject_construction(generator, declaration);

    if !found {
        declaration.kind = kind;
        declaration.name = gm_cursor_name(cur);

        if kind == .ENUM && !declaration.name.count {
            alias := gm_enum_typedef(cur);
            if clang_Cursor_isNull(alias) == 0 enum_alias = gm_build_declaration(alias, clang_getCursorSemanticParent(alias), false);

            if enum_alias {
                declaration.name = Generator_Session.copy_text(session, enum_alias.name);
                declaration.location = enum_alias.location;
            }
        }

        if declaration.name && !enum_alias && !begins_with(declaration.name, "operator") {
            prefix := gm_namespace_prefix(cur);
            if prefix declaration.name = Generator_Session.copy_text(session, tprint("%1%2", prefix, declaration.name));
        }

        // Parameters of a function type are never prepared like top-level declarations, so their output
        // name must already avoid Jai's reserved names (`context`).
        declaration.output_name = Generator_Session.copy_text(session, avoid_reserved_names(declaration.name));
        if !enum_alias fill_location(*declaration.location, cur);

        gm_fill_native_comment(*declaration.comment, cur, declaration.location);
        declaration.storage_class = clang_Cursor_getStorageClass(cur);
        if cur.kind == .ClassTemplate declaration.decl_flags |= .TEMPLATE;
        if clang_isConstQualifiedType(clang_getCursorType(cur)) != 0 || cur.kind == .EnumConstantDecl || gm_is_constant_array(cur) declaration.decl_flags |= .IS_CONST;
    }

    if !found GM_Table.table_add(*generator.declarations_by_cursor, canonical, declaration);

    if !found && (kind == .STRUCT || kind == .ENUM || kind == .NAMESPACE) {
        state: Generator_Session.Scope_State;
        state.declaration = declaration;
        array_add(*session.scope_states, state);
    }

    if kind == .STRUCT && !declaration.type {
        declaration.type = Generator_Session.new_owned(session, CType);
        declaration.type.type_of_struct = cast(*Struct) declaration;
        declaration.type.flags |= .SHARED;

        if gm_is_message_wrapper(cur) {
            // The layout of an Objective-C object belongs to the runtime.
            record := cast(*Struct) declaration;
            record.flags |= ifx gm_is_objc_class_name(generator, record.name) then Struct.Flags.OBJC_INTERFACE else .OBJC_PROTOCOL;
        } else {
            declaration.type.size = clang_Type_getSizeOf(clang_getCursorType(cur));
            declaration.type.alignment = clang_Type_getAlignOf(clang_getCursorType(cur));
            gm_record_categories(cast(*Struct) declaration, cur);
        }
    }

    if clang_Cursor_isNull(parent) == 0 && parent.kind != .TranslationUnit && !c_file_scope_tag {
        parent_canonical := clang_getCanonicalCursor(parent);
        parent_found, parent_declaration := GM_Table.table_find(*generator.declarations_by_cursor, parent_canonical);

        if parent_found declaration.parent = parent_declaration;
        else declaration.parent = gm_build_declaration(parent, clang_getCursorSemanticParent(parent), false, true);
        if kind == .STRUCT && declaration.parent && declaration.parent.decl_flags & .TEMPLATE declaration.decl_flags |= .TEMPLATE;
    }

    if kind == .ENUM && !declaration.type {
        // The enum takes the place of the typedef that names it, and its integer type is the typedef's.
        if enum_alias {
            declaration.type = enum_alias.type;
            enum_alias.decl_flags |= .OMIT_FROM_OUTPUT;
        } else declaration.type = gm_build_type(clang_getEnumDeclIntegerType(cur), cur, false, 0);

        if !declaration.type return null;
    }

    in_cpp_library := (kind == .STRUCT || kind == .NAMESPACE) && gm_in_cpp_library(cur);

    if (type_only && (kind == .STRUCT || kind == .ENUM || kind == .NAMESPACE)) || (in_cpp_library && kind == .NAMESPACE) {
        completed = true;
        return declaration;
    }

    scope_index := gm_scope_index(session, declaration);
    if scope_index >= 0 {
        if session.scope_states[scope_index].stage == .TYPES_ONLY && !only_structs {
            if kind == .STRUCT {
                st := cast(*Struct) declaration;
                st.declarations.count = 0;
            }

            if kind == .ENUM {
                enumeration := cast(*Enum) declaration;
                enumeration.enumerates.count = 0;
            }

            if kind == .NAMESPACE {
                namespace := cast(*Namespace) declaration;
                namespace.declarations.count = 0;
            }
        }

        session.scope_states[scope_index].stage = .BUILDING;
    }

    defer {
        if scope_index >= 0 && session.scope_states[scope_index].stage == .BUILDING session.scope_states[scope_index].stage = .SHELL;
    }

    if kind == .TYPEDEF {
        declaration.type = gm_build_type(clang_getTypedefDeclUnderlyingType(cur), cur, true, 0);
        if !declaration.type return null;

        gm_prepare_typedef(cast(*Typedef) declaration, cur);
        completed = true;

        return declaration;
    }

    if kind == .FUNCTION {
        function := cast(*Function) declaration;

        if cur.kind == .CXXMethod || cur.kind == .Destructor {
            if clang_CXXMethod_isVirtual(cur) != 0 function.flags |= .VIRTUAL;
            if clang_CXXMethod_isPureVirtual(cur) != 0 function.flags |= .PURE_VIRTUAL;
        }

        if clang_getCursorAvailability(cur) == .Deprecated declaration.decl_flags |= .DEPRECATED;

        declaration.type = Generator_Session.new_owned(session, CType);
        declaration.type.size = clang_Type_getSizeOf(clang_getCursorType(cur));
        declaration.type.alignment = clang_Type_getAlignOf(clang_getCursorType(cur));
        declaration.type.type_of_function = gm_build_function_type(cur, clang_getCursorType(cur), function, true, 0);
        if !declaration.type.type_of_function return null;

        printf_options := gm_active_options();
        if printf_options && printf_options.generate_printf_wrappers && gm_takes_printf_format(cur, declaration.type.type_of_function) declaration.decl_flags |= .NEEDS_PRINTF_WRAPPER | .PRINTF_TO_C_FUNCTION;

        if cur.kind == .ObjCInstanceMethodDecl || cur.kind == .ObjCClassMethodDecl {
            declaration.foreign_name = Generator_Session.copy_text(session, declaration.name);
            output := gm_objc_method_name(declaration.name);

            declaration.output_name = Generator_Session.copy_text(session, output);
        } else {
            declaration.foreign_name = gm_symbol_name(cur);
            if !declaration.foreign_name return null;
            if gm_namespace_prefix(cur) declaration.foreign_name = Generator_Session.copy_text(session, declaration.name);
        }

        if cur.kind == .Constructor || cur.kind == .Destructor {
            name := "Destructor";

            if cur.kind == .Constructor {
                name = "Constructor";
                if clang_CXXConstructor_isCopyConstructor(cur) != 0 name = "CopyConstructor";
                if clang_CXXConstructor_isMoveConstructor(cur) != 0 name = "MoveConstructor";
            }

            declaration.name = Generator_Session.copy_text(session, name);
            declaration.output_name = gm_function_output_name(name);
            options := gm_active_options();
            if options && ((cur.kind == .Constructor && (options.strip_flags & .CONSTRUCTORS) != 0) || (cur.kind == .Destructor && (options.strip_flags & .DESTRUCTORS) != 0)) declaration.decl_flags |= .OMIT_FROM_OUTPUT;
        }

        completed = true;

        return declaration;
    }

    if kind == .DECLARATION {
        errors_without_type := session.model_errors;

        declaration.type = gm_build_type(clang_getCursorType(cur), cur, true, 0);

        if !declaration.type && !session.failed && cur.kind == .FieldDecl {
            declaration.type = gm_opaque_member_type(cur);

            if declaration.type {
                session.model_errors = errors_without_type;
                // An array of bytes says nothing of the type's alignment, so the member does.
                declaration.explicit_field_alignment = declaration.type.alignment;
                gm_note_opaque_member(declaration, cur);
            }
        }

        if !declaration.type return null;

        if cur.kind == .FieldDecl {
            declaration.bit_offset_in_parent = clang_Cursor_getOffsetOfField(cur);
            declaration.field_alignment = declaration.type.alignment;
            if clang_Cursor_isBitField(cur) != 0 declaration.bitfield_width = clang_getFieldDeclBitWidth(cur);

            // A flexible array member is a zero-length array after the record's other fields.
            type := declaration.type;
            if type.array_element_type && type.array_element_count < 0 && !type.array_element_count_expression type.array_element_count = 0;
        }

        if cur.kind == .EnumConstantDecl {
            literal := Generator_Session.new_owned(session, Literal);

            if declaration.parent && declaration.parent.type && (declaration.parent.type.number_flags & .SIGNED) != 0 {
                literal.literal_kind = .INTEGER;
                literal.int_value = clang_getEnumConstantDeclValue(cur);
            } else {
                literal.literal_kind = .UNSIGNED_INTEGER;
                literal.uint_value = clang_getEnumConstantDeclUnsignedValue(cur);
            }

            literal.location = declaration.location;
            declaration.expression = cast(*Expression) literal;
        } else if declaration.bitfield_width < 0 && (gm_is_constant_array(cur) || !(declaration.type.array_element_type && declaration.type.array_element_count >= 0)) {
            children := native_children(cur);

            defer array_free(children);

            for child: children if clang_isExpression(child.kind) != 0 && gm_array_bound_position(cur, child) < 0 && gm_follows_declared_name(cur, child) {
                if gm_is_set_at_startup(cur, child) {
                    declaration.decl_flags |= .OMIT_FROM_OUTPUT;
                    break;
                }

                errors_before := session.model_errors;

                if declaration.type.array_element_type && child.kind == .StringLiteral declaration.expression = gm_string_array_expression(child, cur);
                else declaration.expression = gm_build_expression(child, cur);

                if !declaration.expression {
                    // A member or parameter is written without the value: the record and the function are still right.
                    if !session.failed && (cur.kind == .FieldDecl || cur.kind == .ParmDecl) && gm_calls_function(child) {
                        session.model_errors = errors_before;
                        gm_note_lost_initializer(declaration, cur);
                        break;
                    }

                    if !session.failed && session.model_errors == errors_before gm_construction_error("unrepresentable native initializer expression");

                    return null;
                }

                break;
            }
        }

        completed = true;

        return declaration;
    }

    if kind == .ENUM {
        if declaration.type.size > 8 {
            gm_construction_error("enum values wider than 64 bits need an exact literal representation");
            return null;
        }
    }

    if kind == .STRUCT && (cast(*Struct) declaration).flags & (.OBJC_INTERFACE | .OBJC_PROTOCOL) {
        gm_build_message_wrapper(cast(*Struct) declaration, cur);
        if session.failed return null;

        session.scope_states[scope_index].stage = .FULL;
        completed = true;

        return declaration;
    }

    options := gm_active_options();
    restates_c := gm_restates_c_record(cur);
    children: [..] CXCursor;

    if kind == .NAMESPACE children = gm_namespace_children(cur);
    else children = native_children(cur);

    defer array_free(children);

    if kind == .STRUCT {
        st := cast(*Struct) declaration;
        if cur.kind == .UnionDecl st.flags |= .IS_UNION;
        if clang_Cursor_isAnonymous(cur) != 0 st.flags |= .IS_ANON;
        if clang_CXXRecord_isAbstract(cur) != 0 st.flags |= .IS_ABSTRACT;
    }

    for child: children {
        if kind == .STRUCT && (child.kind == .TemplateTypeParameter || child.kind == .NonTypeTemplateParameter || child.kind == .TemplateTemplateParameter) {
            parameter := gm_template_formal(child);
            if !parameter return null;

            record := cast(*Struct) declaration;
            if !array_find(record.template_type_params, parameter) Generator_Session.append_owned(session, *record.template_type_params, parameter);

            continue;
        }

        // What a record of the C++ library holds is the library's own: a header that names one needs its name, its
        // parameters and its size.
        if in_cpp_library continue;

        if kind == .STRUCT && child.kind == .CXXBaseSpecifier {
            if !gm_cpp_base(cast(*Struct) declaration, child) return null;
            continue;
        }

        if clang_isDeclaration(child.kind) == 0 continue;
        if child.kind == .CXXAccessSpecifier continue;

        // The C record has none of the functions its C++ header adds.
        if restates_c && gm_cursor_kind(child) == .FUNCTION continue;

        // A static data member lives outside the record, so it adds no field to the layout.
        if kind == .STRUCT && child.kind == .VarDecl continue;

        // A header can reopen a namespace of a system header, as `std` is reopened to specialize `std::hash`; what the system
        // header declares in it stays out unless the options ask for the namespace.
        ignored_system := kind == .NAMESPACE && options != null && !array_find(options.system_types_to_include, declaration.name) && gr_system_ignored(child, options);
        child_types_only := (only_structs || ignored_system) && kind == .NAMESPACE;
        errors_before := session.model_errors;
        child_declaration := create_declaration(child, cur, child_types_only);

        if !child_declaration {
            if !session.failed && gm_cursor_kind(child) == .FUNCTION && !child_types_only {
                cached, pointer := GM_Table.table_find(*generator.declarations_by_cursor, clang_getCanonicalCursor(child));
                if cached && pointer && pointer.foreign_name child_declaration = pointer;
            }
        }

        if !child_declaration {
            if !session.failed {
                // Unsupported scope declarations can be omitted, but a failed
                // represented instance field cannot silently disappear.
                if kind == .STRUCT && child.kind == .FieldDecl {
                    if session.model_errors == errors_before gm_construction_error("record contains an unrepresentable native field");
                    return null;
                }

                continue;
            }

            return null;
        }

        if ignored_system gr_mark_system(child, child_declaration, options);

        if kind == .STRUCT && !gm_c_file_scope_tag(child, cur) {
            st := cast(*Struct) declaration;

            gm_append_scope_member(session, *st.declarations, child_declaration);

            if child_declaration.kind == .FUNCTION {
                function := cast(*Function) child_declaration;
                if (function.flags & .VIRTUAL) != 0 && !array_find(st.virtual_functions, function) Generator_Session.append_owned(session, *st.virtual_functions, function);

                ft := function.type.type_of_function;
                if ft && (ft.flags & .CONSTRUCTOR) != 0 st.flags |= .HAS_CONSTRUCTOR;
                if ft && (ft.flags & .COPY_CONSTRUCTOR) != 0 st.flags |= .HAS_COPY_CONSTRUCTOR;
                if ft && (ft.flags & .MOVE_CONSTRUCTOR) != 0 st.flags |= .HAS_MOVE_CONSTRUCTOR;
                if ft && (ft.flags & .DESTRUCTOR) != 0 st.flags |= .HAS_DESTRUCTOR;
            }
        }

        if kind == .ENUM gm_append_scope_member(session, *(cast(*Enum) declaration).enumerates, child_declaration);
        if kind == .NAMESPACE gm_append_scope_member(session, *(cast(*Namespace) declaration).declarations, child_declaration);
    }

    if kind == .STRUCT && gm_aligned_as_a_whole(cur, children) Generator_Session.append_owned(session, *session.aligned_as_a_whole, declaration);

    if kind == .STRUCT && options && options.align_packed_records gm_align_packed_record(cast(*Struct) declaration);

    if scope_index >= 0 session.scope_states[scope_index].stage = ifx only_structs && kind == .NAMESPACE then .TYPES_ONLY else .FULL;

    completed = true;

    return declaration;
}

gm_literal_error :: (message: string, report_errors: bool) {
    if report_errors gm_construction_error(message);
}

gm_native_literal :: (cur: CXCursor, _parent: CXCursor, report_errors := true) -> *Literal {
    session := gm_current_session();
    if !session return null;
    if cur.kind == .DeclRefExpr return gm_reference_expression(cur, .{});

    native_type := clang_getCanonicalType(clang_getCursorType(cur));
    payload_type := native_type;

    if payload_type.kind == .Enum payload_type = clang_getEnumDeclIntegerType(clang_getTypeDeclaration(payload_type));

    if payload_type.kind == .Int128 || payload_type.kind == .UInt128 {
        gm_literal_error("128-bit literal evaluation cannot be represented by libclang's 64-bit value accessors", report_errors);
        return null;
    }

    if cur.kind == .CXXNullPtrLiteralExpr || cur.kind == .GNUNullExpr {
        result := Generator_Session.new_owned(session, Literal);
        result.literal_kind = .NULL;
        fill_location(*result.location, cur);
        return result;
    }

    extent := gm_native_string_extent(cur);
    string_shaped := gm_string_source_type(native_type);

    if string_shaped && extent.found && !extent.ambiguous && extent.width != 1 {
        gm_literal_error("wide native string literal requires an explicit encoding conversion", report_errors);
        return null;
    }

    evaluated := clang_Cursor_Evaluate(cur);

    defer if evaluated clang_EvalResult_dispose(evaluated);

    if !evaluated {
        if cur.kind == .StringLiteral && clang_Cursor_isNull(_parent) == 0 && clang_equalCursors(cur, _parent) == 0 && gm_string_source_type(clang_getCanonicalType(clang_getCursorType(_parent))) return gm_native_literal(_parent, clang_getNullCursor(), report_errors);
        return null;
    }

    kind := clang_EvalResult_getKind(evaluated);
    if kind == .UnExposed && extent.found && clang_Cursor_isNull(_parent) == 0 && clang_equalCursors(cur, _parent) == 0 && gm_string_source_type(clang_getCanonicalType(clang_getCursorType(_parent))) {
        return gm_native_literal(_parent, clang_getNullCursor(), report_errors);
    }

    string_kind := kind == .StrLiteral || kind == .ObjCStrLiteral || kind == .CFStr;
    if kind != .Int && kind != .Float && !string_kind return null;

    result := Generator_Session.new_owned(session, Literal);

    fill_location(*result.location, cur);

    if string_kind {
        if !extent.found || extent.ambiguous || extent.width != 1 {
            gm_literal_error("native string evaluation lacks a verified byte extent", report_errors);
            return null;
        }

        pointer := clang_EvalResult_getAsStr(evaluated);
        if !pointer {
            gm_literal_error("native string evaluation returned a null value", report_errors);
            return null;
        }

        text := to_string(pointer);
        if text.count != extent.units {
            gm_literal_error("native string literal contains an embedded NUL or an unsupported evaluation extent", report_errors);
            return null;
        }

        result.literal_kind = .STRING;
        result.string_value = Generator_Session.copy_text(session, text);
    } else if kind == .Float {
        result.literal_kind = .FLOAT;
        result.float_value = clang_EvalResult_getAsDouble(evaluated);
    } else if clang_EvalResult_isUnsignedInt(evaluated) != 0 {
        result.literal_kind = .UNSIGNED_INTEGER;
        result.uint_value = clang_EvalResult_getAsUnsigned(evaluated);
    } else {
        result.literal_kind = .INTEGER;
        result.int_value = clang_EvalResult_getAsLongLong(evaluated);
    }

    return result;
}

// Does `cur` construct a record by giving one argument per field, as `ImVec2(0, 0)` does? Such a call is the
// aggregate `.{0, 0}`; any other constructor may do more than store its arguments.
gm_is_memberwise_construction :: (cur: CXCursor, arguments: s64) -> bool {
    constructor := clang_getCursorReferenced(cur);
    if constructor.kind != .Constructor return false;

    record := clang_getTypeDeclaration(clang_getCursorType(cur));
    if record.kind != .StructDecl && record.kind != .ClassDecl return false;

    fields := 0;
    members := native_children(record);

    defer array_free(members);

    for member: members if member.kind == .FieldDecl fields += 1;

    return fields > 0 && fields == arguments && clang_Cursor_getNumArguments(constructor) == arguments;
}

// Does `cur` copy or move an object of a record type into a new one? The constructor can have no declaration of its own:
// Xcode's libclang shows the implicit copy of a default argument `Vec2(0, 1)` as a call with no name and the one argument.
gm_is_copy_construction :: (cur: CXCursor, argument: CXCursor) -> bool {
    if cur.kind != .CallExpr return false;

    constructor := clang_getCursorReferenced(cur);
    if clang_Cursor_isNull(constructor) == 0 && (constructor.kind != .Constructor || !clang_CXXMethod_isDefaulted(constructor)) return false;

    type := clang_getCanonicalType(clang_getCursorType(cur));

    return type.kind == .Record && clang_equalTypes(type, clang_getCanonicalType(clang_getCursorType(argument))) != 0;
}

// Whether `cast_expression` turns the negative integer `operand` into an unsigned one, as `(uint64_t)-1` does, so that
// its value is not the operand's.
gm_cast_wraps :: (cast_expression: CXCursor, operand: CXCursor) -> bool {
    target := clang_getCanonicalType(clang_getCursorType(cast_expression));
    if target.kind < .UChar || target.kind > .ULongLong return false;

    // Clang can write the conversion once more, as the operand's own.
    written := operand;

    while written.kind == .UnexposedExpr {
        children := native_children(written);

        defer array_free(children);
        if !children.count break;

        written = children[children.count - 1];
    }

    evaluated := clang_Cursor_Evaluate(written);
    if !evaluated return false;

    defer clang_EvalResult_dispose(evaluated);
    if clang_EvalResult_getKind(evaluated) != .Int || clang_EvalResult_isUnsignedInt(evaluated) != 0 return false;

    return clang_EvalResult_getAsLongLong(evaluated) < 0;
}

// Whether `cur` or an expression in it calls a function or a constructor.
gm_calls_function :: (cur: CXCursor, depth := 0) -> bool {
    if cur.kind == .CallExpr return true;
    if depth > 128 return false;

    children := native_children(cur);

    defer array_free(children);
    for child: children if gm_calls_function(child, depth + 1) return true;

    return false;
}

// Records that C++ gives `declaration`, a member or parameter, a value by calling a function, which its Jai
// declaration cannot do: a member carries the note as a comment.
// The bytes of a member whose type has no Jai form, so that the record keeps its layout; null where Clang has no size for
// it, as inside a template, or for a bit field.
gm_opaque_member_type :: (cur: CXCursor) -> *CType {
    native := clang_getCursorType(cur);
    size := clang_Type_getSizeOf(native);
    alignment := clang_Type_getAlignOf(native);
    canonical := clang_getCanonicalType(native).kind;

    // Clang measures a reference as what it refers to; in a record it is a pointer.
    if canonical == .LValueReference || canonical == .RValueReference {
        size = gm_active_generator().pointer_size;
        alignment = size;
    }

    if size <= 0 || alignment <= 0 || clang_Cursor_isBitField(cur) != 0 return null;

    result := Generator_Session.new_owned(gm_current_session(), CType);
    generator := gm_active_generator();

    result.array_element_type = generator.type_def_u8;
    result.array_element_count = size;
    result.size = size;
    result.alignment = alignment;

    return result;
}

gm_note_opaque_member :: (declaration: *Declaration, cur: CXCursor) {
    owner := gm_native_text(clang_getCursorSpelling(clang_getCursorSemanticParent(cur)));
    spelling := gm_native_text(clang_getTypeSpelling(clang_getCursorType(cur)));

    log("Bindings_Generator: warning: the member `%` of `%` is written as its bytes: `%` has no Jai form\n", declaration.name, owner, spelling);
    gm_add_member_note(declaration, tprint("// Its C++ type has no Jai form, so these are the bytes of `%`.", spelling));
}

gm_add_member_note :: (declaration: *Declaration, note: string) {
    text := ifx declaration.comment.text then tprint("%\n%", declaration.comment.text, note) else note;

    declaration.comment.text = Generator_Session.copy_text(gm_current_session(), text);
    if !declaration.comment.location.line declaration.comment.location = declaration.location;
}

gm_note_lost_initializer :: (declaration: *Declaration, cur: CXCursor) {
    parent := clang_getCursorSemanticParent(cur);
    owner := gm_native_text(clang_getCursorSpelling(parent));
    kind := ifx cur.kind == .FieldDecl then "member" else "parameter";

    log("Bindings_Generator: warning: the % `%` of `%` has no default value: C++ computes it with a call\n", kind, declaration.name, owner);

    if cur.kind != .FieldDecl return;

    gm_add_member_note(declaration, "// C++ initializes it with a call, so it starts at zero here.");
}

gm_build_expression :: (cur: CXCursor, parent: CXCursor) -> *Expression {
    session := gm_current_session();
    if !session return null;
    if cur.kind == .DeclRefExpr return cast(*Expression) gm_reference_expression(cur, .{});
    if cur.kind == .UnaryExpr return cast(*Expression) gm_native_literal(cur, parent);
    if cur.kind == .IntegerLiteral || cur.kind == .FloatingLiteral || cur.kind == .CharacterLiteral || cur.kind == .StringLiteral || cur.kind == .CXXBoolLiteralExpr || cur.kind == .CXXNullPtrLiteralExpr || cur.kind == .GNUNullExpr return cast(*Expression) gm_native_literal(cur, parent);

    children := native_children(cur);

    defer array_free(children);
    expressions: [..] CXCursor;

    defer array_free(expressions);
    for child: children if clang_isExpression(child.kind) != 0 array_add(*expressions, child);
    if cur.kind == .CStyleCastExpr && expressions.count > 0 && gm_cast_wraps(cur, expressions[expressions.count - 1]) return cast(*Expression) gm_native_literal(cur, parent);
    if (cur.kind == .UnexposedExpr || cur.kind == .CStyleCastExpr || cur.kind == .CompoundLiteralExpr) && expressions.count > 0 return gm_build_expression(expressions[expressions.count - 1], cur);

    // The type of the cast matters to the value, as in `static_cast<size_t>(-1)`.
    if cur.kind == .CXXStaticCastExpr return cast(*Expression) gm_native_literal(cur, parent);

    // A call the compiler can evaluate to a float, as `NAN` is (`__builtin_nanf("")`), is that value.
    if cur.kind == .CallExpr && clang_getCanonicalType(clang_getCursorType(cur)).kind == .Float {
        value := gm_native_literal(cur, parent, false);
        if value return cast(*Expression) value;
    }

    // A libclang that writes the copy of an object into a default argument wraps the construction in a call that only
    // passes its argument on.
    if expressions.count == 1 && gm_is_copy_construction(cur, expressions[0]) return gm_build_expression(expressions[0], cur);

    if cur.kind == .InitListExpr return gm_aggregate_expression(cur, expressions);
    if cur.kind == .CallExpr && gm_is_memberwise_construction(cur, expressions.count) return gm_aggregate_expression(cur, expressions);
    if cur.kind == .CXXFunctionalCastExpr && expressions.count == 1 && expressions[0].kind == .InitListExpr return gm_build_expression(expressions[0], cur);

    if cur.kind == .ParenExpr && expressions.count == 1 {
        result := Generator_Session.new_owned(session, Paren_Expression);
        result.kind = .PAREN_EXPRESSION;
        result.child = gm_build_expression(expressions[0], cur);
        if !result.child return null;

        return cast(*Expression) result;
    }

    if cur.kind == .UnaryOperator && expressions.count == 1 {
        result := Generator_Session.new_owned(session, Unary_Operator);
        result.kind = .UNARY_OPERATOR;
        result.op = gm_native_text(clang_getUnaryOperatorKindSpelling(clang_getCursorUnaryOperatorKind(cur)));
        result.child = gm_build_expression(expressions[0], cur);
        if !result.child return null;

        return cast(*Expression) result;
    }

    if cur.kind == .BinaryOperator && expressions.count == 2 {
        result := Generator_Session.new_owned(session, Binary_Operator);
        result.kind = .BINARY_OPERATOR;
        result.op = gm_native_text(clang_getBinaryOperatorKindSpelling(clang_getCursorBinaryOperatorKind(cur)));
        result.lhs = gm_build_expression(expressions[0], cur);
        result.rhs = gm_build_expression(expressions[1], cur);
        if !result.lhs || !result.rhs return null;

        return cast(*Expression) result;
    }

    gm_construction_error(tprint("unsupported or malformed native expression shape: % `%`", gm_native_text(clang_getCursorKindSpelling(cur.kind)), gm_native_text(clang_getCursorSpelling(cur))));

    return null;
}
