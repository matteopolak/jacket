// test: only(.LINUX,.MACOS)
// A function-like macro whose body is a comma expression runs each part and returns the last, and one that assigns returns
// nothing. With `log_unsupported` the generator says why it leaves a macro out.
#import "Basic";
#import "String";
B :: #import "Bindings_Generator";

reports: String_Builder;

keep_report :: (message: string, data: *void, info: Log_Info) {
    append(*reports, message);
}

main :: () {
    options: B.Generate_Bindings_Options;

    array_add(*options.source_files, tprint("%driven/generator-function-macro-statements.h", #filepath));
    options.add_generator_command = false;
    options.log_stripped_declarations = false;
    options.log_unsupported = true;
    options.strip_flags = .FUNCTIONS_WITH_VALIST;
    options.bind_function_like_macros = true;

    array_add(*options.function_like_macro_types, .{ name = "ADD_SIZE", parameters = .["*Buffer", "s32"] });
    array_add(*options.function_like_macro_types, .{ name = "SET_COUNT", parameters = .["*Buffer", "s32"] });
    array_add(*options.function_like_macro_types, .{ name = "COUNT_OF", parameters = .["*s32"] });
    for string.["CLEAR", "USES_ASSIGNED", "USES_ADDED", "ADD_ONE"] array_add(*options.function_like_macro_types, .{ name = it, parameters = .["*Buffer"] });

    array_add(*options.function_like_macro_types, .{ name = "ASSIGN_ARGUMENT", parameters = .["s32"] });

    text: string;

    {
        logging := context;
        logging.logger = keep_report;

        push_context logging {
            builder := B.generate_bindings(options);
            text = builder_to_string(*builder);
        }
    }

    report := builder_to_string(*reports);

    print("%\n%\n", text, report);

    for string.[
        "REMOVE :: inline (stack: *Stack, index: s32) {\n    rotate(stack, index, -1);\n    pop(stack, 1);\n}",
        "REMOVE_TWO :: inline (stack: *Stack, index: s32) {\n    REMOVE(stack, index);\n    REMOVE(stack, index);\n}",
        "POP_AND_COUNT :: inline (stack: *Stack) -> s32 {\n    pop(stack, 1);\n    return cast(s32) 4;\n}",
        "IGNORE_RESULT :: inline (stack: *Stack, text: *u8) {\n    push_text(stack, text);\n}",
        "ADD_SIZE :: inline (buffer: *Buffer, amount: s32) {\n    buffer.count += xx amount;\n}",
        "SET_COUNT :: inline (buffer: *Buffer, amount: s32) {\n    buffer.count = xx amount;\n}",
        "CLEAR :: inline (buffer: *Buffer) {\n    SET_COUNT(buffer, 0);\n    buffer.bytes = xx 0;\n}",
    ] assert(contains(text, it), "missing %", it);

    left_out :: (name: string, reason: string) #expand {
        assert(!contains(text, tprint("% ::", name)), "% is left out", name);
        assert(contains(report, tprint("macro % is unsupported: %\n", name, reason)), "the reason for %", name);
    }

    left_out("COUNT_OF", "`sizeof` of an array argument: a procedure receives the array's address");
    left_out("PUSH_LITERAL", "it joins an argument to a string literal, which only a literal in the source can do");
    left_out("NAME_OF", "`#`, `##` and variadic arguments work on the text of a call");
    left_out("USES_ASSIGNED", "it uses the value of an assignment");
    left_out("USES_ADDED", "it uses the value of ADD_SIZE, which assigns");
    left_out("ASSIGN_ARGUMENT", "it assigns to its argument");
    left_out("ADD_ONE", "`++` has no procedure form here");
    left_out("UNTYPED", "its body gives `value` no type, which `function_like_macro_types` can");
    left_out("CALLS_UNTYPED", "it uses UNTYPED, which is left out");
    assert(contains(report, "macro UNKNOWN is unsupported: "), "the compiler's reason");
}

// Ours: generator output for function macro statements
//= exit 0
