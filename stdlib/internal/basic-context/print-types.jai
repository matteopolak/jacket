// The base of the `FormatInt`, `FormatFloat`, `FormatStruct` and `FormatArray` wrappers. `value` is what gets printed.
// Sources: [@gufnz/jai, inlineBug.jai:3], [@rluba/jai-postgres, examples/Jaipgvector.jai:63], [@gabrielmfern/count-lines, count-lines.jai:140]
Formatter :: struct {
    value: Any;
}

// Print settings for one float. Build one with `formatFloat` and pass it to `print` or `tprint` in place of the number.
// Sources: [@jblow-stream-2022-01-23-chadly-sector, 2:30:34], [@mimhufford/adventofcode, 2015/2015.jai:14], [@arjenwitteveen/jai-midi, module.jai:159]
FormatFloat :: struct {
    #as using formatter: Formatter;
    width := -1;
    trailing_width := -1;
    Zero_Removal :: enum {
        YES;
        NO;
        ONE_ZERO_AFTER_DECIMAL;
    }
    zero_removal := Zero_Removal.YES;
    Mode :: enum {
        DECIMAL;
        SCIENTIFIC;
        SHORTEST;
    }
    mode := Mode.DECIMAL;
    thousand_separators := false;
    thousand_separator_character: u8 = #char ",";
    decimal_separator_character: u8 = #char ".";
    exponent_character: u8 = #char "e";
    Positive_Number_Prefix :: enum {
        NONE;
        PLUS;
        SPACE;
    }
    positive_number_prefix := Positive_Number_Prefix.NONE;
}

// Print settings for one struct: the brackets, the separators, when to switch to the long form. Build one with
// `formatStruct`.
// Sources: [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one, 2:20:32], [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 0:01:47], [@weirdbirds/jay_ecs, archetype.jai:199], [@gufnz/jaimodules-ast_utils, examples/build.jai:50]
FormatStruct :: struct {
    #as using formatter: Formatter;
    draw_type_name := false;
    use_long_form_if_more_than_this_many_members := 5;
    separator_between_name_and_value := " = ";
    short_form_separator_between_fields := ", ";
    long_form_separator_between_fields := "; ";
    begin_string := "{";
    end_string := "}";
    indentation_width: s32 = 4;
    use_newlines_if_long_form := false;
    // How many levels of nested structs print with these same settings: 0 for none, -1 for all of them.
    recursive_long_form_depth: s32 = 0;
}

// Print settings for one array: the separator and brackets, and how many elements to show before the output is cut with
// `...`.
//
// ```jai
// numbers := int.[1, 2, 3];
// format := FormatArray.{ value = numbers, separator = " | ", begin_string = "<", end_string = ">" };
// assert(tprint("%", format) == "<1 | 2 | 3>");
// ```
// Sources: [@jblow-stream-2022-01-23-chadly-sector, 2:30:40], [@jblow-stream-2020-12-04-compiler-attacc-bacc-end-3, 4:09:11], [@rluba/jai-postgres, examples/Jaipgvector.jai:62]
FormatArray :: struct {
    #as using formatter: Formatter;
    separator := ", ";
    begin_string := "[";
    end_string := "]";
    printing_stopped_early_string := "...";
    draw_separator_after_last_element := false;
    stop_printing_after_this_many_elements := 100;
}

// The defaults `print` uses when a value has no wrapper: one `FormatInt`, `FormatFloat`, `FormatStruct` and `FormatArray`,
// and how pointers are shown. Set a field of `context.print_style` to change how every later `print` writes that kind of
// value.
//
// ```jai
// old := context.print_style.default_format_float.trailing_width;
// context.print_style.default_format_float.trailing_width = 2;
// assert(tprint("%", 3.14159) == "3.14");
// context.print_style.default_format_float.trailing_width = old;
// ```
// Sources: [@jblow-stream-2024-11-06-compiler-q-september-2024, 1:27:19], [@jblow-stream-2021-07-21-discussion-about-notes, 2:30:02], [@jblow-stream-2021-03-22-finest-worksong-exhuming-mccarthy-strange-one-m5ghhq8wlec, 0:01:47]
Print_Style :: struct {
    default_format_int: FormatInt;
    default_format_float: FormatFloat;
    default_format_struct: FormatStruct;
    default_format_array: FormatArray;
    default_format_absolute_pointer: FormatInt = .{ base = 16, digits_per_comma = 4, comma_string = "_" };
    struct_printer: (builder: *String_Builder, any: Any, struct_printer_data: *void) -> bool;
    struct_printer_data: *void;
    indentation_depth: s32;
    state_flags: enum u32 {
        INSIDE_DATA_STRUCTURE_PRINTING :: 0x1;
    }
    log_runtime_errors := true;
}

// Print settings for one integer. Build one with `formatInt` and pass it to `print` or `tprint` in place of the number.
FormatInt :: struct {
    using #as formatter: Formatter;
    base := 10;
    minimum_digits := 1;
    padding: u8 = #char "0";
    digits_per_comma: u16 = 0;
    comma_string := "";
}
