// PDB 7.0 records (microsoft-pdb, PDB/dbi and PDB/msf; LLVM PDB documentation: PDB info stream, TPI stream).

// A 128-bit identifier in the Windows GUID layout.
GUID :: struct {
    Data1: u32;
    Data2: u16;
    Data3: u16;
    Data4: [8] u8;
}

// A set of small non-negative integers stored as 32-bit words, as the PDB hash table stores its present and deleted bit vectors.
Int_Set :: struct {
    BPW :: 32;

    words: [] u32;
}

// An offset into the name table of a PDB.
String_Offset :: u32;
// An index of a name in the name table of a PDB.
Name_Index :: u32;

// The PDB hash table: entry `i` of `keys` maps to entry `i` of `values`. `present` and `deleted` are the on-disk bit vectors.
Pdb_Map :: struct($Key: Type, $Value: Type) {
    keys: [..] Key;
    values: [..] Value;
    present: Int_Set;
    deleted: Int_Set;
}

// The named-stream table of the PDB info stream: names live in `buffer` as NUL-terminated strings, and the map takes a name's offset to its stream index.
Name_Table :: struct {
    buffer: [] u8;
    string_to_name_map: Pdb_Map(String_Offset, Name_Index);
}

// A PDB file: its header, signature, name table and the types, symbols and streams read from it.
Pdb :: struct {
    header: Pdb_Header;
    signature: GUID;
    name_table: Name_Table;
    contains_id_stream: bool;
    no_type_merge: bool;
    minimal_debug_info: bool;
    tpi: [] *Codeview_Type;
    ipi: [] *Codeview_Type;
    msf: Msf;
}

// First fields of the PDB info stream.
Pdb_Header :: struct {
    version: Pdb_Version;
    signature: u32;
    age: u32;
}

// Version stamps of the PDB info stream.
Pdb_Version :: enum u32 {
    VC2 :: 19941610;
    VC4 :: 19950623;
    VC41 :: 19950814;
    VC50 :: 19960307;
    VC98 :: 19970604;
    VC70 :: 20000404;
    VC70Dep :: 19990604;
    VC80 :: 20030901;
    VC110 :: 20091201;
    VC140 :: 20140508;
}

// Fixed 56-byte header at the start of a TPI or IPI stream.
Tpi_Stream_Header :: struct {
    version: Tpi_Stream_Version;
    header_size: u32;
    type_index_begin: u32;
    type_index_end: u32;
    type_record_bytes: u32;
    hash_stream_index: u16;
    hash_aux_stream_index: u16;
    hash_key_size: u32;
    num_hash_buckets: u32;
    hash_value_buffer_offset: s32;
    hash_value_buffer_length: u32;
    index_offset_buffer_offset: s32;
    index_offset_buffer_length: u32;
    hash_adj_buffer_offset: s32;
    hash_adj_buffer_length: u32;
}

// The version of a type stream. The values are the dates the versions were released, as written in
// the file.
Tpi_Stream_Version :: enum u32 {
    V40 :: 19950410;
    V41 :: 19951122;
    V50 :: 19961031;
    V70 :: 19990903;
    V80 :: 20040203;
}
