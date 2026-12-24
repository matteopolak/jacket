// The records of a `.codex` file. All are packed with no padding and little-endian. The file is the header, then
// every module record, every file record and every procedure record, each followed by the strings it refers to
// (zero-terminated, reached through relative pointers).

// The version control system the build came from.
// Sources: [@jblow-stream-2022-07-13-gnarly-hard-compiler-debugging, 0:13:27], [@jblow-stream-2022-07-11-bananas-resurrection, 0:22:07], [@jblow-stream-2022-07-07-bananas-resurrections, 1:30:01]
Revision_Control_Type :: enum u32 {
    UNKNOWN :: 0;
    NONE :: 1;
    GIT :: 2;
    MERCURIAL :: 3;
    SUBVERSION :: 4;
    PERFORCE :: 5;
}

// Start of the file: describes the build and counts the records that follow.
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 1:33:23], [@jblow-stream-2022-07-06-bananas-resurrections, 0:32:20]
Header_Record :: struct #no_padding {
    magic: u32;
    version: s32;
    time_generated: Apollo_Time;
    OS: Operating_System_Tag;
    revision_control_type: Revision_Control_Type;
    optimization_type: Optimization_Type;
    // Zero. Keeps the counts at fixed offsets.
    unused_flags: [7] u8;
    num_modules: s32 #align 1;
    num_files: s32 #align 1;
    num_procedures: s32 #align 1;
    // Zero. Keeps `reserved` at a fixed offset.
    unused_counts: [6] u8;
    reserved: [256] u8;
    project_name: Relative_String(s16) #align 1;
    executable_name: Relative_String(s16) #align 1;
    // The strings are stored in the order project, executable, comment, url.
    url_or_generation_command: Relative_String(s16) #align 1;
    comment: Relative_String(s16) #align 1;
    // Zero. Pads the header to 332 bytes.
    unused_end: [2] u8;
}

// A module the build imported.
// Sources: [@jblow-2023-05-15-treemap-viewer-part-4, 0:56:14], [@jblow-stream-2022-07-07-bananas-resurrections, 1:30:01], [@jblow-stream-2022-07-06-bananas-resurrections, 0:06:50]
Module_Record :: struct #no_padding {
    module_type: type_of(Message_Import.module_type);
    module_name: Relative_String(s16);
    fully_pathed_filename: Relative_String(s16);
}

// A source file the build loaded, with the index of the module it belongs to.
// Sources: [@jblow-2023-05-15-treemap-viewer-part-4, 0:56:21], [@jblow-stream-2022-07-11-bananas-resurrection, 0:22:07], [@jblow-stream-2022-07-07-bananas-resurrections, 1:25:17]
File_Record :: struct #no_padding {
    fully_pathed_filename: Relative_String(s16);
    module_index: s32;
    from_a_string: bool;
}

// A typechecked procedure body: where it is, how large it is, its [Metrics], its name and its signature.
// Sources: [@jblow-stream-2022-07-07-bananas-resurrections, 2:40:13], [@jblow-2023-05-15-treemap-viewer-part-4, 0:56:21], [@jblow-stream-2022-07-11-bananas-resurrection, 0:22:07]
Procedure_Record :: struct #no_padding {
    file_index: s32;
    l0: s32;
    c0: s32;
    l1: s32;
    c1: s32;
    procedure_flags: type_of(Code_Procedure_Header.procedure_flags);
    num_expressions: u32;
    metrics: Metrics;
    name: Relative_String(s16);
    // The procedure's signature as written: its parameters and results.
    type: Relative_String(s16);
}

// A `.codex` file's bytes with its records indexed. `memory` and `header` borrow the file bytes;
// the index arrays belong to the helper (see `deinit`).
// Sources: [@nick-celestin-zizic/joogle, codex_view/src/main.jai:77]
Codex_Help :: struct {
    memory: [] u8;
    header: *Header_Record;
    modules: [] *Module_Record;
    files: [] *File_Record;
    procedures: [] *Procedure_Record;
}

#scope_file
#import "Basic";
#import "Compiler";
#import "Relative_Pointers";
