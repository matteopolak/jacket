#scope_module

// Names that cannot be written as they are in a generated binding. They get a suffix.
RESERVED_NAMES :: string.["cast", "context", "false", "is_constant", "null", "remove", "true", "type_info", "xx", "interface", "Any", "bool", "float", "float32", "float64", "int", "s16", "s32", "s64", "s8", "string", "u16", "u32", "u64", "u8", "v128", "void", "Code"];

// Type names that cannot be written as they are in a generated binding.
RESERVED_TYPE_NAMES :: string.["Type"];

// The names of C typedefs that are replaced by the type they stand for, so `size_t` is written as
// an integer type.
TYPEDEFS_TO_UNWRAP :: string.["int8_t", "uint8_t", "int16_t", "uint16_t", "int32_t", "uint32_t", "int64_t", "uint64_t", "intptr_t", "size_t", "ssize_t", "ptrdiff_t", "__ssize_t", "__size_t", "off_t", "loff_t", "off64_t", "daddr_t", "__daddr_t", "caddr_t", "__caddr_t", "swblk_t", "__int8_t", "__uint8_t", "__int16_t", "__uint16_t", "__int32_t", "__uint32_t", "__int64_t", "__uint64_t", "__u8", "__u16", "__u32", "__u64", "__s8", "__s16", "__s32", "__s64", "u_int8_t", "u_int16_t", "u_int32_t", "u_int64_t", "u_char", "u_int", "u_short", "u_long", "u_quad_t", "u_quad", "quad_t", "qaddr_t", "uint", "ushort", "ulong", "uchar", "uintptr_t", "boolean_t", "wchar_t", "BYTE", "CHAR", "UCHAR", "DOUBLE", "DWORD", "DWORD_PTR", "FLOAT", "FLOAT32", "FLOAT64", "INT", "INT16", "INT32", "INT64", "INT8", "INT_PTR", "LONG", "LONGLONG", "LONG_PTR", "PWSTR", "LPCSTR", "LPCVOID", "LPCWSTR", "LPSTR", "LPVOID", "LPWSTR", "LPDWORD", "SHORT", "UINT", "UINT16", "UINT32", "UINT64", "UINT8", "UINT_PTR", "ULONG", "ULONG64", "ULONG_PTR", "ULONGLONG", "USHORT", "WCHAR", "WORD", "FARPROC", "integer_t", "natural_t", "SInt8", "SInt16", "SInt32", "SInt64", "UInt8", "UInt16", "UInt32", "UInt64", "UniChar"];

// Prefixes of typedef names that are replaced by the type they stand for.
TYPEDEF_PREFIXES_TO_UNWRAP :: string.["__darwin_", "__kernel_"];

// Macros that are not written to the binding.
MACROS_TO_IGNORE :: string.["__GCC_HAVE_DWARF2_CFI_ASM", "WIN32_LEAN_AND_MEAN"];
