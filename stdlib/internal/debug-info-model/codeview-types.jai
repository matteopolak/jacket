#scope_file
#import "Debug_Info";
#import "Basic";
#scope_export

// Builtin type records for the ids below 0x1000, indexed by id.
cv_builtin_records := #run build_builtin_table();

// Returns a newly allocated display name for a builtin type id, for example `unsigned int`.
// Returns an empty string for ids of 0x1000 or more and for unknown builtins.
// A pointer mode in bits 8-11 is appended as ` *[mode=N]`; modes above 7 give an empty string.
cv_builtin_type_for :: (type_id: Cv_Type_Ref) -> string {
    raw := cast(u32) type_id;
    if raw >= 0x1000 return "";

    name: string;

    if raw & 0xff == {
        case 0x00; name = "no type";
        case 0x02; name = "absolute";
        case 0x03; name = "void";
        case 0x08; name = "HRESULT";
        case 0x10; name = "char";
        case 0x11; name = "short";
        case 0x12; name = "long";
        case 0x13; name = "long long";
        case 0x20; name = "unsigned char";
        case 0x21; name = "unsigned short";
        case 0x22; name = "unsigned long";
        case 0x23; name = "unsigned long long";
        case 0x30; name = "bool8";
        case 0x31; name = "bool16";
        case 0x32; name = "bool32";
        case 0x33; name = "bool64";
        case 0x40; name = "float";
        case 0x41; name = "double";
        case 0x46; name = "float16";
        case 0x68; name = "s8";
        case 0x69; name = "u8";
        case 0x70; name = "char";
        case 0x71; name = "wchar_t";
        case 0x72; name = "s16";
        case 0x73; name = "u16";
        case 0x74; name = "int";
        case 0x75; name = "unsigned int";
        case 0x76; name = "s64";
        case 0x77; name = "u64";
        case 0x7a; name = "char16_t";
        case 0x7b; name = "char32_t";
        case; return "";
    }

    mode := (raw >> 8) & 15;
    if mode == 0 return copy_string(name);
    if mode > 7 return "";

    return sprint("% *[mode=%]", name, mode);
}

#scope_module
build_builtin_table :: () -> [0x1000] Codeview_Builtin {
    table: [0x1000] Codeview_Builtin;

    for 0..0xfff table[it].id = cast(Cv_Type_Ref) it;

    return table;
}
