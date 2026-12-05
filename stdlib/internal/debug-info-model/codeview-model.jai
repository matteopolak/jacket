#scope_file
#import "Debug_Info";
#scope_export

// Index into a PDB type stream. Values below 0x1000 name built-in types.
Dbg_Type_Id :: #type,distinct u32;

// Index into the ID stream (function IDs, string IDs, build info).
Dbg_Item_Id :: #type,isa Dbg_Type_Id;

// Offset of an entry in the file checksum subsection.
Dbg_Codeview_File_Checksum_Id :: #type,isa u32;

// Offset of a string in the string table subsection.
Dbg_Codeview_String_Table_Id :: #type,isa u32;

// The type of a column number in a CodeView line record.
Dbg_Codeview_Column_Type :: u16;

// Common header of every type, ID and leaf record. Concrete records embed it first, so a pointer to a record converts to `*Codeview_Type`.
Dbg_Codeview_Type :: struct {
    kind: Codeview_Leaf_Type;
}

// Common header of every symbol record. Concrete records embed it first.
Dbg_Codeview_Symbol :: struct {
    symbol_type: Codeview_Symbol_Type;
}
