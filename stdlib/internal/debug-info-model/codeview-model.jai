#scope_file
#import "Debug_Info";
#scope_export

// Index into a PDB type stream. Values below 0x1000 are builtin types.
Dbg_Type_Id :: #type,distinct u32;

// Index into the ID stream, which holds function ids, string ids and build info.
Dbg_Item_Id :: #type,isa Dbg_Type_Id;

// Byte offset of an entry in the file checksum subsection.
Dbg_Codeview_File_Checksum_Id :: #type,isa u32;

// Byte offset of a string in the string table subsection.
Dbg_Codeview_String_Table_Id :: #type,isa u32;

// Storage type of a column number in a line record.
Dbg_Codeview_Column_Type :: u16;

// Header shared by every type, id and leaf record. Concrete records embed it as their first member, so a pointer to one converts to `*Codeview_Type`.
Dbg_Codeview_Type :: struct {
    kind: Codeview_Leaf_Type;
}

// Header shared by every symbol record. Concrete records embed it as their first member.
Dbg_Codeview_Symbol :: struct {
    symbol_type: Codeview_Symbol_Type;
}
