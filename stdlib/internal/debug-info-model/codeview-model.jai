#scope_file
#import "Debug_Info";
#scope_export

// Index into a PDB type stream. Values below 0x1000 are builtin types.
Cv_Type_Ref :: #type,distinct u32;

// Index into the ID stream, which holds function ids, string ids and build info.
Cv_Id_Ref :: #type,isa Cv_Type_Ref;

// Byte offset of an entry in the file checksum subsection.
Cv_Checksum_Ref :: #type,isa u32;

// Byte offset of a string in the string table subsection.
Cv_String_Ref :: #type,isa u32;

// Storage type of a column number in a line record.
Cv_Column_Number :: u16;

// Header shared by every type, id and leaf record. Concrete records embed it as their first member, so a pointer to one converts to `*Codeview_Type`.
Cv_Type_Record :: struct {
    kind: Codeview_Leaf_Type;
}

// Header shared by every symbol record. Concrete records embed it as their first member.
Cv_Symbol_Record :: struct {
    symbol_type: Codeview_Symbol_Type;
}
