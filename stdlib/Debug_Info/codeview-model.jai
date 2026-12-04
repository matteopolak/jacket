// CodeView records shared by the type, symbol and line parsers.

// Index into a PDB type stream. Values below 0x1000 name built-in types.
Type_Id :: #type,distinct u32;

// Index into the ID stream (function IDs, string IDs, build info).
Item_Id :: #type,isa Type_Id;

// Offset of an entry in the file checksum subsection.
Codeview_File_Checksum_Id :: #type,isa u32;

// Offset of a string in the string table subsection.
Codeview_String_Table_Id :: #type,isa u32;

// The type of a column number in a CodeView line record.
Codeview_Column_Type :: u16;

// Common header of every type, ID and leaf record. Concrete records embed it first, so a pointer to a record converts to `*Codeview_Type`.
Codeview_Type :: struct {
    kind: Codeview_Leaf_Type;
}

// Common header of every symbol record. Concrete records embed it first.
Codeview_Symbol :: struct {
    symbol_type: Codeview_Symbol_Type;
}

// A file named in the file checksum subsection.
Codeview_File_Checksum :: struct {
    id: Codeview_File_Checksum_Id;
    filename_id: Codeview_String_Table_Id;
    checksum_type: Checksum_Type;
    checksum: [] u8;

    Checksum_Type :: enum u8 {
        NONE :: 0;
        MD5 :: 1;
        SHA1 :: 2;
        SHA_256 :: 3;
    }
}

// One code-offset to source-line entry. Bits 0-23 of `line_and_delta_and_flag` are the line, bits 24-30 the distance to the last line of the statement, and bit 31 marks a statement.
Codeview_Line_Info :: struct {
    text_offset: u32;
    line_and_delta_and_flag: u32;
}

// Lines of one source file inside a line sequence.
Codeview_Lines_File_Block :: struct {
    file_id: Codeview_File_Checksum_Id;
    lines: [] Codeview_Line_Info;
    columns: [] Codeview_Column_Type;
}

// The lines of one contiguous code range.
Codeview_Line_Info_Sequence :: struct {
    text_offset: u32;
    segment_index: u16;
    flags: Flags;
    length_in_bytes: u32;
    file_blocks: [..] Codeview_Lines_File_Block;

    Flags :: enum u16 {
        HAS_COLUMNS :: 0x0001;
    }
}

// Source position of an inlined function's body, from the inlinee lines subsection.
Codeview_Inlinee_Line_Info :: struct {
    inlinee: Type_Id;
    file_id: Codeview_File_Checksum_Id;
    source_line: u32;
    extra_files: [] u32;
}

// Everything read from the C13 subsections of one module, plus the type and ID records of the PDB it belongs to.
Codeview_Debug_Info :: struct {
    types: [] *Codeview_Type;
    ids: [] *Codeview_Type;
    symbols: [..] *Codeview_Symbol;
    string_table: [] u8;
    file_checksums: [..] Codeview_File_Checksum;
    line_info: [..] Codeview_Line_Info_Sequence;
    inlinee_line_info: [..] Codeview_Inlinee_Line_Info;
}

// Subsection kinds of the C13 debug-symbol stream (cvinfo.h, DEBUG_S_SUBSECTION_TYPE).
Codeview_Symbol_Section :: enum u32 {
    SYMBOLS :: 0xF1;
    LINES :: 0xF2;
    STRING_TABLE :: 0xF3;
    FILE_CHECKSUMS :: 0xF4;
    FRAME_DATA :: 0xF5;
    INLINEELINES :: 0xF6;
    CROSS_SCOPE_IMPORTS :: 0xF7;
    CROSS_SCOPE_EXPORTS :: 0xF8;
    IL_LINES :: 0xF9;
    FUNC_MDTOKEN_MAP :: 0xFA;
    TYPE_MDTOKEN_MAP :: 0xFB;
    MERGED_ASSEMBLYINPUT :: 0xFC;
    COFF_SYMBOL_RVA :: 0xFD;
    IGNORE :: 0x80000000;
}

// Layout of an inlinee lines entry: the plain form, or the form that lists extra files.
Codeview_Inlinee_Source_Variant :: enum u32 {
    NORMAL :: 0;
    EX :: 1;
}
