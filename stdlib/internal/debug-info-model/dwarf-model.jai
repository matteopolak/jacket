#scope_file
#import "Debug_Info";
#import "Bucket_Array";
#scope_export

// One compilation unit: the producer, source language and name, the range of code it covers, and
// what it declares.
Dbg_Compilation_Unit :: struct {
    producer: string;
    language: Dwarf_Language;
    name: string;
    statement_list: u64;
    low_pc: u64;
    high_pc: u64;
    types: [..] Dbg_Debug_Type;
    line_info: Dbg_Line_Info;
    subprograms: Bucket_Array(Subprogram, 32);
    globals: [..] Dbg_Declaration;
}

// A type entry of a compilation unit; `offset` is its position in the unit, which other entries use to refer to it.
Dbg_Debug_Type :: struct {
    offset: s64;
    tag: Dwarf_Tag;
    name: string;
    size: u64;
    base_type: Dwarf_Base_Type;
}

// A procedure: its name and linkage name, where it is declared, its type and the range of code it
// covers.
Subprogram :: struct {
    name: string;
    linkage_name: string;
    external: bool;
    decl_file_id: Dbg_Dwarf_File_Id;
    decl_line: u32;
    type_id: u32;
    is_main: bool;
    calling_convention: u8;
    low_pc: u64;
    high_pc: u64;
    all_blocks: Bucket_Array(Lexical_Block, 8);
    root_block: *Lexical_Block;
}

// A parameter or variable.
Dbg_Declaration :: struct {
    tag: Dwarf_Tag;
    name: string;
    decl_file_id: Dbg_Dwarf_File_Id;
    decl_line: u32;
    type_id: u32;
    kind: enum {
        PARAMETER;
        VARIABLE;
    };
}

// Index into the file table of a line number program.
Dbg_Dwarf_File_Id :: #type,isa u32;

// An entry of the file table of a line number program: the `path` and the index of its directory.
Dbg_File_Info :: struct {
    dir_id: u64;
    path: string;
}

// A run of rows: `addresses[i]` is the address of `mappings[i]`.
Line_Info_Sequence :: struct {
    addresses: [..] u64;
    mappings: [..] Line_Mapping;
}

// A line number program: the directories and files it names, and the sequences of line rows.
Dbg_Line_Info :: struct {
    dirs: [..] string;
    files: [..] Dbg_File_Info;
    sequences: [..] Line_Info_Sequence;
}

// A call frame instruction with its decoded operands.
Dbg_Call_Frame_Address_Instruction :: struct {
    type: Call_Frame_Address_Instruction_Type;
    arg1: Argument;
    arg2: Argument;

    Argument :: union {
        uvalue: u64;
        svalue: s64;
    }
}
