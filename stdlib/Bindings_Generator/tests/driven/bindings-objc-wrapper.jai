#import "Basic";
#import "File";
#import "String";
B :: #import "Bindings_Generator";

errors: int;

capture_error :: (_text: string, _data: *void, info: Log_Info) {
    if info.common_flags & .ERROR errors += 1;
}

main :: () {
    args := get_command_line_arguments();

    defer array_free(args);
    assert(args.count == 2);
    generator: B.Generator;
    options: B.Generate_Bindings_Options;

    push_context {
        B.init_generator(*generator, options);
        defer B.deinit_generator(*generator);
        // Native argument names may coincide with independently chosen locals.
        receiver := B.Declaration.{ output_name = "__objc_call_0", type = generator.type_def_ptr_void };
        value := B.Declaration.{ output_name = "__objc_selector_0", type = generator.type_def_s32 };
        signature := B.Function_Type.{ flags = .OBJC_METHOD, return_type = generator.type_def_s32 };

        array_add(*signature.arguments, *receiver, *value);
        defer array_free(signature.arguments);
        type := B.CType.{ type_of_function = *signature };
        library := B.Library_Info.{ identifier = "native" };
        function := B.Function.{ kind = .FUNCTION, name = "adjust:", output_name = "adjust", type = *type, library = *library, foreign_name = "adjust:" };
        output: String_Builder;

        defer free_buffers(*output);
        append(*output, "native :: #library \"independent_objc\";\n");
        B.print_function(*output, *function, null, function.foreign_name);
        assert(!output.failed);
        // A class method has no receiver argument: it is sent to the class found by the name of its scope.
        class_signature := B.Function_Type.{ flags = .OBJC_CLASS_METHOD, return_type = generator.type_def_s32 };

        array_add(*class_signature.arguments, *value);
        defer array_free(class_signature.arguments);
        class_type := B.CType.{ type_of_function = *class_signature };
        class_function := B.Function.{ kind = .FUNCTION, name = "adjust:", output_name = "class_adjust", type = *class_type, library = *library, foreign_name = "adjust:" };
        owner := B.Struct.{ kind = .STRUCT, name = "IndependentToolsMessage", output_name = "IndependentToolsMessage" };

        B.print_function(*output, *class_function, *owner, class_function.foreign_name);
        assert(!output.failed);
        // Each result goes through the entry of the runtime its CPU has for it: only x64 has another one, for records of more than
        // 16 bytes.
        signature.return_type = generator.type_def_float64;
        function.output_name = "halve";
        function.foreign_name = "halve:";
        B.print_function(*output, *function, null, function.foreign_name);

        append(*output, "Pair :: struct { first: s64; second: s64; }\nTriple :: struct { first: s64; second: s64; third: s64; }\n");
        pair := B.Struct.{ kind = .STRUCT, output_name = "Pair" };
        pair_type := B.CType.{ type_of_struct = *pair, size = 16, alignment = 8 };

        pair.type = *pair_type;
        signature.return_type = *pair_type;
        function.output_name = "pair";
        function.foreign_name = "pair:";
        B.print_function(*output, *function, null, function.foreign_name);
        before := builder_to_string(*output, do_reset = false);

        defer free(before);
        assert(!contains(before, "_stret") && !contains(before, "_fpret"));
        triple := B.Struct.{ kind = .STRUCT, output_name = "Triple" };
        triple_type := B.CType.{ type_of_struct = *triple, size = 24, alignment = 8 };

        triple.type = *triple_type;
        signature.return_type = *triple_type;
        function.output_name = "triple";
        function.foreign_name = "triple:";
        B.print_function(*output, *function, null, function.foreign_name);
        assert(!output.failed);
        text := builder_to_string(*output);

        defer free(text);
        assert(contains(text, "#if CPU == .X64 {") && contains(text, "objc_msgSend_stret"));
        assert(write_entire_file(args[1], text));

        for index: 0..1 {
            invalid: String_Builder;

            defer free_buffers(*invalid);
            append(*invalid, "preserved");
            signature.return_type = generator.type_def_s32;
            signature.arguments.count = ifx index == 0 then 0 else 2;
            signature.flags = ifx index == 0 then .OBJC_METHOD else .OBJC_METHOD | .VARIADIC;

            push_context {
                context.logger = capture_error;
                B.print_function(*invalid, *function, null, function.foreign_name);
            }

            assert(invalid.failed && builder_string_length(*invalid) == 9 && errors == (index + 1) * 3);
        }
    }

    print("ok\n");
}
