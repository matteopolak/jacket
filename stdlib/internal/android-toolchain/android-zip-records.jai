#scope_file
#import "Android/Toolchain";
#import "Basic";
#scope_export

// Compression method codes as ZIP numbers them.
Entry_Method :: enum u16 {
    NONE :: 0;
    SHRUNK :: 1;
    REDUCED_1 :: 2;
    REDUCED_2 :: 3;
    REDUCED_3 :: 4;
    REDUCED_4 :: 5;
    IMPLODED :: 6;
    DEFLATE :: 8;
    DEFLATE64 :: 9;
    BZIP2 :: 12;
    LZMA :: 14;
    ZSTD :: 93;
}

// Version number 2.0, enough to extract stored and deflated entries.
ARCHIVE_VERSION_20 :: 20;

// Size in bytes of a [Local_Entry_Header].
LOCAL_ENTRY_HEADER_SIZE :: 30;

// Written before each entry's data; the name and the extra field follow it.
Local_Entry_Header :: struct #no_padding {
    MAGIC: u32 : 0x04034b50;

    magic: u32 = MAGIC;
    version_needed: u16;
    flags: u16;
    method: Entry_Method;
    mod_time: u16;
    mod_date: u16;
    crc: u32 #align 1;
    compressed_size: u32 #align 1;
    uncompressed_size: u32 #align 1;
    name_length: u16;
    extra_length: u16;
}

// One central directory entry; the name, the extra field and the comment follow it.
Central_Entry_Header :: struct #no_padding {
    MAGIC: u32 : 0x02014b50;

    magic: u32 = MAGIC;
    version_made_by: u16;
    version_needed: u16;
    flags: u16;
    method: Entry_Method;
    mod_time: u16;
    mod_date: u16;
    crc: u32;
    compressed_size: u32;
    uncompressed_size: u32;
    name_length: u16;
    extra_length: u16;
    comment_length: u16;
    first_disk: u16;
    internal_attributes: u16;
    external_attributes: u32 #align 1;
    local_header_offset: u32 #align 1;
}

// The last record of the file; the archive comment follows it.
End_Record :: struct #no_padding {
    MAGIC: u32 : 0x06054b50;

    magic: u32 = MAGIC;
    disk: u16;
    directory_disk: u16;
    entries_on_disk: u16;
    entries_total: u16;
    directory_size: u32;
    directory_offset: u32;
    comment_length: u16;
}
