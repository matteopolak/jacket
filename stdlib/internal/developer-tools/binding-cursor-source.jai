// Returns `location` written as `file:line:column`, with the file name in lowercase and, on Windows too, `/` between
// folders, so that a test for part of a path is the same on every system.
//
// File names are cached in the active generator. Asserts that a generator is active and `location` has a
// file. The caller frees the result.
// Sources: [@valigo-2025-11-05-systems-programming-linux-jai-test-runner, 2:27:53], [@valigo-2025-10-26-native-desktop-programming-immediate-mode-ui, 1:38:07], [@valigo-2025-10-22-automatic-error-handling-crazy-jai, 3:00:34]
to_string :: (location: Location) -> string {
    generator := gp_current_generator();

    assert(generator != null && location.file != null, "Bindings_Generator: location requires live native file and generator");
    found, filename := GM_Table.table_find(*generator.filenames, location.file);
    if !found {
        native := clang_getFileName(location.file);

        defer clang_disposeString(native);
        session := gm_current_session();

        assert(session != null, "Bindings_Generator: filename cache needs active ownership");
        filename = Generator_Session.copy_text(session, to_string(clang_getCString(native)));
        to_lower_in_place(filename);
        #if OS == .WINDOWS path_overwrite_separators(filename, #char "/");
        GM_Table.table_add(*generator.filenames, location.file, filename);
    }

    return sprint("%:%:%", filename, location.line, location.column);
}

#scope_module

// Logs a message prefixed with the position of the cursor `cur`, written as `file:line:column`.
log_at_cursor :: (cur: CXCursor, format_string: string, args: ..Any, loc := #caller_location, flags := Log_Flags.NONE, user_flags: u32 = 0) {
    position: Location;

    fill_location(*position, cur);

    prefix := to_string(position);

    defer free(prefix);

    Binding_Diagnostic_Basic.log("%: %", prefix, tprint(format_string, ..args), loc = loc, flags = flags, user_flags = user_flags);
}

// Appends the template arguments of `ty` to `arguments`, and returns whether `ty` is a template
// specialization and how many of `children` were used.
//
// Returns false, with nothing appended, when `arguments` is null, `ty` is not a template specialization or
// its arguments cannot be built.
fill_template_arguments :: (ty: CXType, arguments: *[..] *Expression, children: [] CXCursor, location_cur: CXCursor) -> bool, int {
    if !arguments return false, 0;

    native := ty;
    if native.kind == .Elaborated native = clang_Type_getNamedType(native);
    if clang_Type_getNumTemplateArguments(native) < 0 return false, 0;

    application, consumed := create_elaborated_type(ty, children, location_cur);
    if !application return false, 0;
    for parameter: application.template_instantiation_params array_add(arguments, parameter);

    return true, consumed;
}

// Appends the template arguments written after the identifier `expr` to `arguments`.
//
// Type references become type-reference expressions and other children become the expressions they convert
// to. Returns false when `expr` is not an identifier literal, when there is no active session, when a
// template reference is ambiguous, or when a child cannot be converted; in that last case a placeholder named
// `__Unsupported_Template_Argument` is appended and an error is logged.
fill_template_arguments_for_expression :: (expr: *Literal, arguments: *[..] *Expression, children: [] CXCursor, parent: CXCursor) -> bool {
    if !expr || expr.literal_kind != .IDENTIFIER || !expr.identifier || !arguments || children.count < 0 || (children.count && !children.data) return false;

    session := gm_current_session();
    if !session return false;

    initial_reference := false;

    for child: children {
        if child.kind == .NamespaceRef continue;

        if child.kind == .TemplateRef {
            if initial_reference || find_referenced_declaration(child) != expr.identifier {
                log_error("Bindings_Generator: ambiguous nested template-reference arguments\n");
                return false;
            }

            initial_reference = true;
            continue;
        }

        converted: *Expression;

        if child.kind == .TypeRef {
            type := create_type(clang_getCursorType(child), child);
            if !type return false;

            reference := Generator_Session.new_owned(session, Type_Reference);
            reference.kind = .TYPE_REFERENCE;
            reference.type = type;
            converted = cast(*Expression) reference;
        } else {
            expression, skip := create_expression_from_cursor(child, parent);
            if !skip converted = expression;
        }

        if !converted {
            type := Generator_Session.new_owned(session, CType);
            type.hardcoded_jai_string = "__Unsupported_Template_Argument";
            reference := Generator_Session.new_owned(session, Type_Reference);
            reference.kind = .TYPE_REFERENCE;
            reference.type = type;
            array_add(arguments, cast(*Expression) reference);
            log_error("Bindings_Generator: unsupported native template argument child\n");

            return false;
        }

        array_add(arguments, converted);
    }

    return true;
}

// Returns a copy of the spelling of `cur`, or with `all_info` that spelling followed by the cursor kind and
// type in parentheses. The caller frees the result.
as_str :: (cur: CXCursor, all_info := false) -> string {
    spelling := clang_getCursorSpelling(cur);

    defer clang_disposeString(spelling);
    text := to_string(clang_getCString(spelling));
    if !all_info return copy_string(text);

    kind := clang_getCursorKindSpelling(cur.kind);

    defer clang_disposeString(kind);
    type := as_str(clang_getCursorType(cur));

    defer free(type);

    return sprint("% (%, %)", text, to_string(clang_getCString(kind)), type);
}

// Returns a copy of the spelling of `ty`. The caller frees the result.
as_str :: (ty: CXType) -> string {
    spelling := clang_getTypeSpelling(ty);
    defer clang_disposeString(spelling);
    return copy_string(to_string(clang_getCString(spelling)));
}

// Returns the spellings of the tokens of `cur`, concatenated without separators and without comments.
//
// For a cursor with no tokens, returns the spelling of the token at its location. Returns an empty string,
// with an error logged, for a null cursor or one without a translation unit. The caller frees a non-empty
// result.
raw_tokens_string_from_cursor :: (cur: CXCursor) -> string {
    if clang_Cursor_isNull(cur) != 0 {
        log_error("Bindings_Generator: cannot reconstruct tokens from a null cursor\n");
        return "";
    }

    unit := clang_Cursor_getTranslationUnit(cur);
    if !unit {
        log_error("Bindings_Generator: cursor token reconstruction requires a live translation unit\n");
        return "";
    }

    tokens: *CXToken;
    count: u32;

    clang_tokenize(unit, clang_getCursorExtent(cur), *tokens, *count);
    defer if tokens clang_disposeTokens(unit, tokens, count);

    if count && !tokens {
        log_error("Bindings_Generator: libclang did not provide cursor token storage\n");
        return "";
    }

    builder: String_Builder;

    defer free_buffers(*builder);

    if !count {
        token := clang_getToken(unit, clang_getCursorLocation(cur));
        if !token return "";

        defer clang_disposeTokens(unit, token, 1);
        spelling := clang_getTokenSpelling(unit, token.*);

        defer clang_disposeString(spelling);

        return copy_string(to_string(clang_getCString(spelling)));
    }

    for index: 0..cast(int) count - 1 {
        token := tokens[index];
        // This API returns concatenated spellings, not reconstructed source.
        if clang_getTokenKind(token) == .Comment continue;

        spelling := clang_getTokenSpelling(unit, token);
        text := to_string(clang_getCString(spelling));

        append(*builder, text);
        clang_disposeString(spelling);
    }

    return builder_to_string(*builder);
}

#scope_module

// The macros' values are read from one translation unit that declares a variable of each macro's type, so the
// headers are parsed once however many macros they define.
Binding_Probe :: struct {
    generator: *Generator;
    unit: CXTranslationUnit;
    names: [..] string;
    cursors: [..] CXCursor;
    failed: [..] bool;
}

binding_probe: Binding_Probe;

BINDING_PROBE_PREFIX :: "__jai_bindings_probe_";

Binding_Evaluation_Capture :: struct {
    saved_context: #Context;
    probe: *Binding_Probe;
}

binding_evaluation_cursor :: (cur: CXCursor, _parent: CXCursor, data: CXClientData) -> CXChildVisitResult #c_call {
    capture := cast(*Binding_Evaluation_Capture) data;

    push_context {
        context = capture.saved_context;
        if cur.kind != .VarDecl return .Continue;

        spelling := clang_getCursorSpelling(cur);

        defer clang_disposeString(spelling);
        text := to_string(clang_getCString(spelling));
        if !begins_with(text, BINDING_PROBE_PREFIX) return .Continue;

        index := 0;
        for digit: slice(text, BINDING_PROBE_PREFIX.count, text.count - BINDING_PROBE_PREFIX.count) index = index * 10 + (digit - #char "0");
        if index >= 0 && index < capture.probe.cursors.count capture.probe.cursors[index] = cur;
    }

    return .Continue;
}

// Whether `unit` is the shared probe unit, which [binding_release_evaluation_probe] disposes.
binding_probe_unit_is_shared :: (unit: CXTranslationUnit) -> bool {
    return unit != null && unit == binding_probe.unit;
}

// Disposes the translation unit that the macro evaluations share. Call it once the macros are evaluated.
binding_release_evaluation_probe :: () {
    if binding_probe.unit clang_disposeTranslationUnit(binding_probe.unit);

    array_free(binding_probe.names);
    array_free(binding_probe.cursors);
    array_free(binding_probe.failed);
    binding_probe = .{};
}

// Parses the generator's headers once more with a variable declared for every object-like macro.
binding_build_probe :: (input: *Generator_Session.Parse_Input, generator: *Generator, also: string) -> bool {
    binding_release_evaluation_probe();

    for index: 0..cast(s64) clang_getNumDiagnostics(generator.translation_unit) - 1 {
        diagnostic := clang_getDiagnostic(generator.translation_unit, cast(u32) index);

        defer clang_disposeDiagnostic(diagnostic);
        severity := clang_getDiagnosticSeverity(diagnostic);
        if severity == .Error || severity == .Fatal {
            log_error("Bindings_Generator: original parse has native errors; evaluation configuration unavailable\n");
            return false;
        }
    }

    probe := *binding_probe;
    probe.generator = generator;

    for member: generator.global_scope.members {
        if !member || member.kind != .MACRO_DEFINITION || array_find(probe.names, member.name) continue;
        array_add(*probe.names, member.name);
    }

    if also.count && !array_find(probe.names, also) array_add(*probe.names, also);

    lines: String_Builder;

    defer free_buffers(*lines);

    for name, index: probe.names print_to_builder(*lines, "__typeof__((%1)) %2% = %1;\n", name, BINDING_PROBE_PREFIX, index);
    if lines.failed return false;

    appended := builder_to_string(*lines);

    defer free(appended);
    first_line: int;
    probe.unit, first_line = binding_parse_probe_source(input, generator, appended);
    if !probe.unit return false;

    array_resize(*probe.cursors, probe.names.count);
    array_resize(*probe.failed, probe.names.count);

    for index: 0..cast(s64) clang_getNumDiagnostics(probe.unit) - 1 {
        diagnostic := clang_getDiagnostic(probe.unit, cast(u32) index);

        defer clang_disposeDiagnostic(diagnostic);
        severity := clang_getDiagnosticSeverity(diagnostic);
        if severity != .Error && severity != .Fatal continue;

        file: CXFile;
        line: u32;

        clang_getExpansionLocation(clang_getDiagnosticLocation(diagnostic), *file, *line, null, null);

        macro := cast(s64) line - first_line;
        if macro >= 0 && macro < probe.failed.count probe.failed[macro] = true;

        options := gp_current_options();
        if options && options.log_unsupported {
            text := clang_formatDiagnostic(diagnostic, clang_defaultDiagnosticDisplayOptions());
            defer clang_disposeString(text);
            log_error("Bindings_Generator: unsupported macro evaluation: %\n", to_string(clang_getCString(text)));
        }
    }

    capture: Binding_Evaluation_Capture;
    capture.saved_context = context;
    capture.probe = probe;
    clang_visitChildren(clang_getTranslationUnitCursor(probe.unit), binding_evaluation_cursor, *capture);

    return true;
}

// Parses the generator's primary source once more with `lines` appended. Returns the unit, which the caller disposes,
// and the line of the first of `lines`; the unit is null when the parse fails.
binding_parse_probe_source :: (input: *Generator_Session.Parse_Input, generator: *Generator, lines: string) -> CXTranslationUnit, int {
    primary: string;
    found_primary := false;

    for overlay: input.overlays if overlay.filename == input.filename {
        primary = overlay.contents;
        found_primary = true;
    }

    filename := to_c_string(input.filename);

    strings: [..] *u8;
    arguments: [..] *u8;
    overlays: [..] CXUnsavedFile;

    array_add(*strings, filename);

    defer {
        for text: strings free(text);
        array_free(strings);
        array_free(arguments);
        array_free(overlays);
    }

    if !found_primary {
        file := clang_getFile(generator.translation_unit, filename);
        contents := gm_file_contents(generator.translation_unit, file);

        if !file || (!contents.data && contents.count) || contents.count < 0 {
            log_error("Bindings_Generator: actual primary parse bytes unavailable for macro evaluation\n");
            return null, 0;
        }

        primary = contents;
    }

    if primary.count < 0 || (primary.count && !primary.data) {
        log_error("Bindings_Generator: malformed primary parse bytes\n");
        return null, 0;
    }

    source: String_Builder;

    defer free_buffers(*source);
    append(*source, primary);
    // A header may include the primary source back, before what the lines name is defined: only the outermost reads them.
    append(*source, "\n#if __INCLUDE_LEVEL__ == 0\n");

    // The line of the first appended line: after the primary's lines, the blank one and the directive.
    first_line := 3;
    for byte: primary if byte == #char "\n" first_line += 1;

    append(*source, lines);
    append(*source, "#endif\n");
    if source.failed return null, 0;

    contents := builder_to_string(*source);

    defer free(contents);

    for argument: input.arguments {
        if !binding_parse_text_valid(argument, true) {
            log_error("Bindings_Generator: malformed actual native parse argument\n");
            return null, 0;
        }

        native := to_c_string(argument);

        array_add(*strings, native);
        array_add(*arguments, native);
    }

    for overlay: input.overlays {
        if overlay.filename == input.filename continue;

        native: CXUnsavedFile;
        native.Filename = to_c_string(overlay.filename);
        array_add(*strings, native.Filename);
        native.Contents = overlay.contents.data;
        native.Length = cast(type_of(native.Length)) overlay.contents.count;
        array_add(*overlays, native);
    }

    primary_overlay: CXUnsavedFile;
    primary_overlay.Filename = filename;
    primary_overlay.Contents = contents.data;
    primary_overlay.Length = cast(type_of(primary_overlay.Length)) contents.count;
    array_add(*overlays, primary_overlay);

    unit: CXTranslationUnit;
    status := clang_parseTranslationUnit2(generator.clang_index, filename, arguments.data, cast(s32) arguments.count, overlays.data, cast(u32) overlays.count, 0, *unit);

    if status != .Success || !unit {
        log_error("Bindings_Generator: evaluation parse failed with native status %\n", status);
        if unit clang_disposeTranslationUnit(unit);
        return null, 0;
    }

    return unit, first_line;
}

// The value of the macro `expression` as a variable of the shared probe unit, which the caller must not dispose.
//
// `available` is false when the probe could not be built, and `supported` when the macro has no value of a type.
binding_open_evaluation_probe :: (input: *Generator_Session.Parse_Input, expression: string) -> CXTranslationUnit, CXCursor, available: bool, supported: bool {
    empty := clang_getNullCursor();
    generator := gp_current_generator();

    if !input || !generator || !generator.clang_index || !generator.translation_unit || !input.filename || !expression {
        log_error("Bindings_Generator: macro evaluation requires exact live canonical parse inputs\n");
        return null, empty, false, false;
    }

    if input.arguments.count < 0 || input.arguments.count > 0x7fffffff || (input.arguments.count && !input.arguments.data) || input.overlays.count < 0 || input.overlays.count > 0xfffffffe || (input.overlays.count && !input.overlays.data) {
        log_error("Bindings_Generator: malformed macro evaluation parse-input receipt\n");
        return null, empty, false, false;
    }

    if !binding_parse_text_valid(input.filename, false) {
        log_error("Bindings_Generator: malformed actual native source filename\n");
        return null, empty, false, false;
    }

    for overlay: input.overlays {
        if !binding_parse_text_valid(overlay.filename, false) || overlay.contents.count < 0 || (overlay.contents.count && !overlay.contents.data) {
            log_error("Bindings_Generator: malformed actual native unsaved overlay\n");
            return null, empty, false, false;
        }
    }

    // A macro the generator does not hold, which a caller may check by itself, joins a probe built for it.
    if binding_probe.generator != generator || !binding_probe.unit || !array_find(binding_probe.names, expression) {
        if !binding_build_probe(input, generator, expression) {
            binding_release_evaluation_probe();
            return null, empty, false, false;
        }
    }

    for name, index: binding_probe.names {
        if name != expression continue;

        cursor := binding_probe.cursors[index];

        return binding_probe.unit, cursor, true, !binding_probe.failed[index] && clang_Cursor_isNull(cursor) == 0;
    }

    return null, empty, true, false;
}

binding_parse_text_valid :: (text: string, allow_empty: bool) -> bool {
    if text.count < 0 || (text.count && !text.data) || (!allow_empty && !text.count) return false;
    for byte: text if byte == 0 return false;
    return true;
}

Cursor_Capture :: struct {
    saved_context: #Context;
    cursors: [..] CXCursor;
}

capture_native_cursor :: (cursor: CXCursor, _parent: CXCursor, data: CXClientData) -> CXChildVisitResult #c_call {
    capture := cast(*Cursor_Capture) data;

    push_context {
        context = capture.saved_context;
        array_add(*capture.cursors, cursor);
    }

    return .Continue;
}

native_children :: (cursor: CXCursor) -> [..] CXCursor {
    capture: Cursor_Capture;
    capture.saved_context = context;
    clang_visitChildren(cursor, capture_native_cursor, *capture);
    return capture.cursors;
}

#scope_module

// The text libclang holds of `file`, whose `data` is null when it holds none.
gm_file_contents :: (translation_unit: CXTranslationUnit, file: CXFile) -> string {
    // The C function gives the length as a `size_t`.
    size: #ifx size_of(*void) == 4 then u32 else u64;
    data := clang_getFileContents(translation_unit, file, *size);

    return .{ cast(s64) size, data };
}

#scope_file
#import "Basic";
#import "String";
Binding_Diagnostic_Basic :: #import "Basic";
