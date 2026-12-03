// One entry of a zip file's central directory. Field names are the ones of the central directory
// record in the ZIP format.
Zip_Entry :: struct {
    // A view into the directory's `memory_block`.
    filename: string;
    position_in_file: s64;

    version_made_by: u16;
    version_needed_to_extract: u16;

    bit_flag: u16;
    crc: u32;
    compressed_len: u32;
    chunk_len: u32;
    name_len: u16;
    extra_field_len: u16;
    file_comment_len: u16;
    internal_attributes: u16;
    external_attributes: u32;
    chunk_offset: u32;
}

// The central directory of a zip file and, when it was loaded with `close_file = false`, the open file.
Zip_Directory :: struct {
    name := "";
    entries: [..] Zip_Entry;

    // The bytes the entry names point into.
    memory_block: string;
    file: File;
}

#scope_module
#import "Basic";
#import "File";
