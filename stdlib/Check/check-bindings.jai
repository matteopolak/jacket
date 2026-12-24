// Checks that the foreign name of an `#elsewhere` procedure header matches its Jai signature for the given
// operating system and CPU, and returns whether it does.
//
// Mismatches are logged as problems. Returns true without checking when the header is not `#elsewhere`,
// when its Jai and foreign names are the same, or when the target is not supported.
// Sources: [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 2:37:19], [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:34:01]
verify_elsewhere_binding :: (header: *Code_Procedure_Header, os: Operating_System_Tag, cpu: CPU_Tag) -> bool {
    if !header return binding_problem(null, "null procedure header");
    if !(header.procedure_flags & .ELSEWHERE) || header.name == header.foreign_function_name return true;
    // A plain C name (`#foreign libc "abs"`) carries no types to compare.
    if !binding_name_is_mangled(header.foreign_function_name) return true;

    windows := os == .WINDOWS;
    supported := windows || os == .LINUX || os == .MACOS || os == .IOS || os == .ANDROID || (os == .NN_SWITCH2 && cpu == .ARM64);

    if !supported || (cpu != .X64 && cpu != .ARM64) {
        if !binding_target_reported {
            log("Check: mangled binding verification is unavailable for target %/%\n", os, cpu);
            binding_target_reported = true;
        }

        return true;
    }

    info := binding_base_type(header.type);
    if !info || info.type != .PROCEDURE return binding_problem(header, "missing procedure type metadata");

    procedure := cast(*Type_Info_Procedure) info;
    receiver: s64;

    if header.procedure_flags & .CPP_METHOD receiver = 1;
    if receiver > procedure.argument_types.count return binding_problem(header, "C++ method has no receiver argument");

    signature := binding_parse(header.foreign_function_name.data, header.foreign_function_name.count, cast(s32) windows, cast(s32) ifx windows then 4 else 8);

    if !signature return binding_problem(header, "native signature parser returned no result");

    #if DEBUG_BINDINGS {
        binding_pool_total += signature.used_bytes;
        binding_pool_peak = max(binding_pool_peak, signature.used_bytes);
    }

    if signature.status != 0 return binding_problem(header, tprint("could not parse foreign signature (%)", to_string(signature.error)));

    count := binding_argument_count(signature.arguments, signature.argument_count, procedure.argument_types.count - receiver);

    if count != procedure.argument_types.count - receiver return binding_problem(header, "foreign argument count does not match Jai declaration");

    for index: 0..count - 1 {
        if !binding_same_type(signature.arguments[index], procedure.argument_types[index + receiver])
            return binding_problem(header, tprint("foreign argument % type does not match Jai declaration", index + 1));
    }

    if signature.result && !binding_same_returns(signature.result, procedure.return_types)
        return binding_problem(header, "encoded foreign return type does not match Jai declaration");

    return true;
}

// Logs the peak and total number of bytes the binding checks used for parsing mangled types.
// Sources: [@jblow-stream-2025-02-22-compiler-refactoring-improving-some-internal, 2:37:19], [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:39:56]
print_binding_check_memory_stats :: () {
    log("Check: mangled-type pool peak=% bytes cumulative=% bytes\n", binding_pool_peak, binding_pool_total);
}

// Prints the statistics of [print_binding_check_memory_stats] when the module is built with
// [DEBUG_BINDINGS]; otherwise does nothing.
// Sources: [@jblow-stream-2022-07-18-line-must-be-drawn-here, 0:39:56], [@jblow-stream-2021-09-16-value, 0:31:38], [@jblow-stream-delivering-value-people, 1:27:33]
finish_error_checking :: () {
    #if DEBUG_BINDINGS print_binding_check_memory_stats();
}

#scope_file
#import "Basic";
#import "Compiler";

// The records and the reader of the helper library, from its header `check-native/check.h`.
Check_Native :: #import "internal/bindings/check-native";

Binding_Native_Type :: Check_Native.developer_check_type;
Binding_Signature :: Check_Native.developer_check_signature;
binding_parse :: Check_Native.developer_check_parse;

// The records have a 64-bit host's layout. With narrower pointers (a wasm32 target) `verify_elsewhere_binding` has
// already returned: the target is not one the parser supports.
#if size_of(*void) == 8 {
    #assert size_of(Binding_Native_Type) == 48;
    #assert size_of(Binding_Signature) == 48;
}

binding_pool_peak: s64;
binding_pool_total: s64;
binding_target_reported: bool;

// Whether `name` is a C++ symbol in the Itanium (`_Z`, or `__Z` on macOS) or Microsoft (`?`) form.
binding_name_is_mangled :: (name: string) -> bool {
    starts :: (text: string, prefix: string) -> bool {
        return text.count >= prefix.count && string.{ prefix.count, text.data } == prefix;
    }

    return starts(name, "_Z") || starts(name, "__Z") || starts(name, "?");
}

binding_base_type :: (type: *Type_Info) -> *Type_Info {
    for depth: 0..63 {
        if !type || type.type != .VARIANT return type;
        type = (cast(*Type_Info_Variant) type).variant_of;
    }

    return null;
}

// Whether the C++ type `native` is the Jai type `name`, whose name leaves the namespaces out.
binding_same_name :: (native: string, name: string) -> bool {
    if native == name return true;

    start := native.count - name.count;
    if !name || start < 2 || native[start - 1] != #char ":" || native[start - 2] != #char ":" return false;

    return string.{ name.count, native.data + start } == name;
}

// How many of a C++ function's `count` parameters a Jai declaration with `declared` arguments has to match. The type of
// a `#c_call` procedure does not record a trailing `..Any`, so C's `...` may have no argument to compare with.
binding_argument_count :: (arguments: **Binding_Native_Type, count: s64, declared: s64) -> s64 {
    if count > 0 && declared == count - 1 && arguments[count - 1].kind == .OTHER && arguments[count - 1].bytes < 0 return declared;

    return count;
}

binding_same_returns :: (native: *Binding_Native_Type, returns: [] *Type_Info, depth := 0) -> bool {
    if returns.count == 0 return native && native.kind == .VOID;
    return returns.count == 1 && binding_same_type(native, returns[0], depth + 1);
}

binding_same_type :: (native: *Binding_Native_Type, type: *Type_Info, depth := 0) -> bool {
    if !native || depth >= 64 return false;

    type = binding_base_type(type);
    if !type return false;
    if native.kind == .VOID return type.type == .VOID;
    if native.kind == .BOOL return type.type == .BOOL;

    if native.kind == .SIGNED || native.kind == .UNSIGNED {
        if type.type != .INTEGER || type.runtime_size != native.bytes return false;
        return (cast(*Type_Info_Integer) type).signed == (native.kind == .SIGNED);
    }

    if native.kind == .CHAR return type.type == .INTEGER && type.runtime_size == native.bytes;

    if native.kind == .OTHER {
        if type.type != .ARRAY return false;

        array := cast(*Type_Info_Array) type;

        // `..Any` for C's `...`, and the bytes the generator writes for a wide `long double`.
        if native.bytes < 0 return array.array_type == .VIEW && array.element_type.type == .ANY;

        element := cast(*Type_Info_Integer) array.element_type;

        return native.bytes > 0 && array.array_type == .FIXED && array.array_count == native.bytes && element.type == .INTEGER && element.runtime_size == 1;
    }

    if native.kind == .FLOAT return type.type == .FLOAT && type.runtime_size == native.bytes;

    if native.kind == .POINTER {
        // Jai procedure values already represent native function pointers.
        if type.type == .PROCEDURE && native.child && native.child.kind == .PROCEDURE return binding_same_type(native.child, type, depth + 1);
        if type.type != .POINTER return false;
        return binding_same_type(native.child, (cast(*Type_Info_Pointer) type).pointer_to, depth + 1);
    }

    if native.kind == .NAMED {
        if !native.name return false;
        if type.type == .STRUCT return binding_same_name(to_string(native.name), (cast(*Type_Info_Struct) type).name);
        if type.type == .ENUM return binding_same_name(to_string(native.name), (cast(*Type_Info_Enum) type).name);
        return false;
    }

    if native.kind == .FIXED_ARRAY {
        if type.type != .ARRAY return false;
        array := cast(*Type_Info_Array) type;
        return array.array_type == .FIXED && array.array_count == native.extent && binding_same_type(native.child, array.element_type, depth + 1);
    }

    if native.kind == .PROCEDURE {
        if type.type != .PROCEDURE return false;

        procedure := cast(*Type_Info_Procedure) type;
        count := binding_argument_count(native.arguments, native.argument_count, procedure.argument_types.count);

        if !(procedure.procedure_flags & .IS_C_CALL) || procedure.argument_types.count != count return false;
        if !binding_same_returns(native.child, procedure.return_types, depth + 1) return false;
        for argument, index: procedure.argument_types if !binding_same_type(native.arguments[index], argument, depth + 1) return false;

        return true;
    }

    return false;
}

binding_problem :: (header: *Code_Procedure_Header, message: string) -> bool {
    location: Source_Code_Location;

    if header {
        location.line_number = header.l0;
        location.character_number = header.c0;
        if header.enclosing_load location.fully_pathed_filename = header.enclosing_load.fully_pathed_filename;
    }

    compiler_report(tprint("Check: %", message), loc = location, mode = .ERROR_CONTINUABLE);

    return false;
}
