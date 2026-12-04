// Prints expressions with their source text, value and type: `print_vars(x, y + 1)`.
//
// [print_vars] writes to standard output, [log_vars] to the logger and [print_vars_to] to a string builder. A
// [Print_Vars_Config] changes how a line is laid out.

#load "print-vars.jai";

// How a line of output is laid out. A line is `before_name`, the name, `after_name`, `before_value`, the value,
// `after_value`, `before_type`, the type, `after_type` and `line_separator`, without the parts `control_flags` leaves out.
//
// ```jai
// config: Print_Vars_Config;
// config.control_flags = .PRINT_NAME | .PRINT_VALUE;
// config.after_name = ": ";
// builder: String_Builder;
// defer free_buffers(*builder);
// print_helper(*builder, config, 1, 1, "n", "5", s32);
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "n: 5\n");
// ```
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 0:19:40]
Print_Vars_Config :: struct {
    // The parts of a line to print.
    control_flags: Print_Parts = .PRINT_NAME | .PRINT_VALUE | .PRINT_TYPE;

    // How a name or value is padded to the width of the longest one in its column.
    name_indentation: Indentation = .LEFT_JUSTIFIED;
    value_indentation: Indentation = .LEFT_JUSTIFIED;

    // Text around the name, the value and the type.
    before_name := "";
    after_name := " = ";
    before_value := "";
    after_value := "";
    before_type := " (";
    after_type := ")";

    // Text that ends a line.
    line_separator := "\n";

    Print_Parts :: enum_flags u32 {
        PRINT_NAME;
        PRINT_VALUE;
        PRINT_TYPE;
    }

    Indentation :: enum u8 {
        // No padding.
        NONE;
        // Padding after the text.
        LEFT_JUSTIFIED;
        // Padding before the text.
        RIGHT_JUSTIFIED;
    }
}
