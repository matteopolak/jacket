// The records of a `.codex` file. They are written and read as they are in memory, little-endian, so
// the field order and the `#align 1` marks are the file format.
//
// The file is the header, then one record per module, per file and per procedure. The bytes of a
// record's strings follow the record, each with a trailing zero. A string field is a length and a
// relative offset to its bytes.

Revision_Control_Type :: enum u64 {
    UNKNOWN :: 0;
    SVN :: 1;
    GIT :: 2;
    KRAMPVS :: 3;
    MERCURIAL :: 4;
    PERFORCE :: 5;
}

// 332 bytes at the start of the file. `magic` is 0x05040003 (the bytes 03 00 04 05) and `version` is 2.
// The strings of the header follow it in the order project name, executable name, comment, URL.
Header_Record :: struct {
    magic: u32;
    version: u32;

    time_generated: Apollo_Time #align 1;
    revision_control_type: Revision_Control_Type #align 1;
    revision_number: u64 #align 1;

    num_modules: s32 #align 1;
    num_files: s32 #align 1;
    num_procedures: s32 #align 1;

    reserved: [256] u8;

    OS: Operating_System_Tag;
    optimization_type: Optimization_Type;

    project_name: Relative.Relative_String(s16);
    executable_name: Relative.Relative_String(s16);
    url_or_generation_command: Relative.Relative_String(s16);
    comment: Relative.Relative_String(s16);
}

// A module the build imported: 9 bytes.
Module_Record :: struct {
    module_type: type_of(Message_Import.module_type) #align 1;
    module_name: Relative.Relative_String(s16) #align 1;
    fully_pathed_filename: Relative.Relative_String(s16) #align 1;
}

// A source file the build read: 9 bytes. `module_index` counts the module records.
File_Record :: struct {
    fully_pathed_filename: Relative.Relative_String(s16) #align 1;
    module_index: s32 #align 1;
    from_a_string: bool #align 1;
}

// A procedure with its source span and metrics: 80 bytes. `file_index` counts the file records.
Procedure_Record :: struct {
    file_index: s32 #align 1;

    // First and last line and column of the procedure.
    l0: s32 #align 1;
    c0: s32 #align 1;
    l1: s32 #align 1;
    c1: s32 #align 1;

    procedure_flags: type_of(Code_Procedure_Header.procedure_flags) #align 1;
    num_expressions: u32 #align 1;
    metrics: Metrics #align 1;

    name: Relative.Relative_String(s16) #align 1;
}

// A `.codex` file read into memory by `make_help`. `memory` is the caller's buffer; the records and
// their strings point into it, and only the three arrays are owned by the help.
Codex_Help :: struct {
    memory: [] u8;
    header: *Header_Record;

    modules: [] *Module_Record;
    files: [] *File_Record;
    procedures: [] *Procedure_Record;
}

#scope_file
#import "Compiler";
Relative :: #import "Relative_Pointers";
