#scope_file
#import "Debug_Info";
#import "Bucket_Array";
#scope_export

// A compilation unit: producer, language and name, the code range it covers, and its declarations.
Dwarf_Unit :: struct {
    producer: string;
    language: Dwarf_Language;
    name: string;
    statement_list: u64;
    low_pc: u64;
    high_pc: u64;
    types: [..] Dwarf_Type_Entry;
    line_info: Dwarf_Line_Table;
    subprograms: Bucket_Array(Subprogram, 32);
    globals: [..] Dwarf_Symbol_Entry;
}

// A type entry of a compilation unit. Other entries refer to it by `offset`, its position in the unit.
Dwarf_Type_Entry :: struct {
    offset: s64;
    tag: Dwarf_Tag;
    name: string;
    size: u64;
    base_type: Dwarf_Base_Type;
}

// A procedure: names, declaration site, type and code range.
Subprogram :: struct {
    name: string;
    linkage_name: string;
    external: bool;
    decl_file_id: Dwarf_File_Ref;
    decl_line: u32;
    type_id: u32;
    is_main: bool;
    calling_convention: u8;
    low_pc: u64;
    high_pc: u64;
    all_blocks: Bucket_Array(Lexical_Block, 8);
    root_block: *Lexical_Block;
}

// A parameter or a variable.
Dwarf_Symbol_Entry :: struct {
    tag: Dwarf_Tag;
    name: string;
    decl_file_id: Dwarf_File_Ref;
    decl_line: u32;
    type_id: u32;
    kind: enum {
        PARAMETER;
        VARIABLE;
    };
}

// Index into the file table of a line number program.
Dwarf_File_Ref :: #type,isa u32;

// A file table entry of a line number program: `path` and the index of its directory.
Dwarf_File_Table :: struct {
    dir_id: u64;
    path: string;
}

// One sequence of line rows; `addresses[i]` is the address of `mappings[i]`.
Line_Info_Sequence :: struct {
    addresses: [..] u64;
    mappings: [..] Line_Mapping;
}

// A line number program: its directory and file tables and its row sequences.
Dwarf_Line_Table :: struct {
    dirs: [..] string;
    files: [..] Dwarf_File_Table;
    sequences: [..] Line_Info_Sequence;
}

// A decoded call frame instruction.
Dwarf_Cfa_Op :: struct {
    type: Call_Frame_Address_Instruction_Type;
    arg1: Argument;
    arg2: Argument;

    Argument :: union {
        uvalue: u64;
        svalue: s64;
    }
}
