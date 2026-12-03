// Prints expressions together with their source text and type: `print_vars(x, y + 1)`.
//
// This file holds the layout settings; the procedures are in internal/developer-tools/print-vars.jai.

// Layout of the lines `print_vars` and its relatives produce. Each line is
// `<before_name><name><after_name><before_value><value><after_value><before_type><type><after_type><line_separator>`,
// leaving out the parts `control_flags` turns off.
Print_Vars_Config :: struct {
    // Which parts of a line are printed.
    control_flags: enum_flags u32 {
        PRINT_NAME :: 0x1;
        PRINT_VALUE :: 0x2;
        PRINT_TYPE :: 0x4;
    } = xx 0x7;

    before_name := "";
    after_name := " = ";

    before_value := "";
    after_value := " (";

    before_type := "";
    after_type := ")";

    line_separator := "\n";

    // Where padding goes when a column is wider than its text.
    Indentation :: enum u8 {
        NONE;
        LEFT_JUSTIFIED;
        RIGHT_JUSTIFIED;
    }

    name_indentation := Indentation.LEFT_JUSTIFIED;
    value_indentation := Indentation.LEFT_JUSTIFIED;
}

#load "../internal/developer-tools/print-vars.jai";
#import "Basic";
