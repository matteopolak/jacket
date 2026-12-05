// CodeView records shared by the type, symbol and line parsers.

// A file named in the file checksum subsection.
Codeview_File_Checksum :: struct {
    id: Dbg_Codeview_File_Checksum_Id;
    filename_id: Dbg_Codeview_String_Table_Id;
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
    file_id: Dbg_Codeview_File_Checksum_Id;
    lines: [] Codeview_Line_Info;
    columns: [] Dbg_Codeview_Column_Type;
}

// Source position of an inlined function's body, from the inlinee lines subsection.
Codeview_Inlinee_Line_Info :: struct {
    inlinee: Dbg_Type_Id;
    file_id: Dbg_Codeview_File_Checksum_Id;
    source_line: u32;
    extra_files: [] u32;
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

#scope_file
#import "internal/debug-info-model";
