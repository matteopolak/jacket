// Writes a C header for the exported procedures and types of a program.
//
// Pass every compiler message to [handle_message] during the build, then call [generate_header] with the
// output path. A zero-initialized [Header_Info] is ready to use; set its options first.
//
// Only procedures with the C calling convention get a declaration, `main` is skipped, polymorphic structs are
// left out and procedure values are written as `void *`. Types the header can't represent are logged as
// errors.

// What [handle_message] has collected for one header, plus the options for [generate_header].
Header_Info :: struct {
    prefix_enum_values: bool; // Prefixes each enum member with the uppercase letters of the enum's name and `_`.
    enum_internal_types: bool; // Writes enums with a fixed underlying integer type, which needs C23.
    jai_type_prefix: string; // Prepended to emitted type names. Procedure, field and member names are unchanged.
    exported_procedures: [..] *Code_Declaration; // Filled by [handle_message].
    exported_types: Table(*Type_Info, string); // Exported types and their C names. Filled by [handle_message].
    name_types: Table(string, *Type_Info); // The same pairs, keyed by name.
    ordered_types: [..] *Type_Info; // Exported types in the order they were found.
    type_resizable_array: *Type_Info; // The compiler's `Resizable_Array` descriptor, if seen.
    type_array_view_8: *Type_Info; // `Array_View_8`.
    type_array_view_16: *Type_Info; // `Array_View_16`.
    type_array_view_32: *Type_Info; // `Array_View_32`.
    type_array_view_64: *Type_Info; // `Array_View_64`.
    type_type_info: *Type_Info; // `Type_Info`.
    type_newstring: *Type_Info; // `Newstring`.
    type_any: *Type_Info; // `Any_Struct`.
}

#load "../internal/developer-tools/c-header.jai";

#scope_file
#import "Basic";
#import "Compiler";
#import "Hash_Table";
#import "File";
