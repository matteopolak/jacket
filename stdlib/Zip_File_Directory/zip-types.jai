#scope_module
// One entry of a zip file's central directory. The size fields keep the central directory's names: `compressed_len`
// is the compressed size and `chunk_len` the uncompressed size. `filename` points into the directory's
// `memory_block`.
Zip_Entry :: struct {
    // Where this entry's central directory record starts in the file.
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
    // Offset of the entry's local file header.
    chunk_offset: u32;
    filename: string;
}
#scope_export

#scope_module
// The table of contents of a zip file, read by [load_zip_directory].
Zip_Directory :: struct {
    // The file, still open when `load_zip_directory` was asked to keep it.
    file: File;
    name: string;
    entries: [..] Zip_Entry;
    // The central directory bytes that every entry's `filename` points into.
    memory_block: string;
}
#scope_export

#scope_file
#import "File";
