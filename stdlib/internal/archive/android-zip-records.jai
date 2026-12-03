// The record layouts of a ZIP32 file as PKWARE APPNOTE.TXT describes them (sections 4.3.7, 4.3.12
// and 4.3.16). The structs are written to files as they are in memory, so they are packed: every
// field after an odd offset is aligned to one byte and the structs have no padding.

// Compression methods from APPNOTE.TXT section 4.4.5.
Zip_Compression_Method :: enum u16 {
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
    MP3 :: 94;
    XZ :: 95;
    JPEG :: 96;
    WAV_PACK :: 97;
    PPMD :: 98;
}

// The word for "version 2.0, MS-DOS attributes": the version a reader needs for deflate and folders.
ZIP_VERSION_DEFAULT: u16 : 0x0014;

// Precedes each file's data: 30 bytes, then the name and the extra field.
Zip_Local_File_Header :: struct {
    SIGNATURE: u32 : 0x04034b50;

    signature: u32 = SIGNATURE;
    version_needed_to_extract: u16;
    general_purpose_bit_flag: u16;
    compression_method: Zip_Compression_Method;
    last_mod_file_time: u16;
    last_mod_file_date: u16;
    crc_32: u32 #align 1;
    compressed_size: u32 #align 1;
    uncompressed_size: u32 #align 1;
    filename_length: u16 #align 1;
    extra_field_length: u16 #align 1;
} #no_padding

// One entry of the central directory: 46 bytes, then the name, extra field and comment.
Zip_Central_Directory_Header :: struct {
    SIGNATURE: u32 : 0x02014b50;

    signature: u32 = SIGNATURE;
    version_made_by: u16;
    version_needed_to_extract: u16;
    general_purpose_bit_flag: u16;
    compression_method: Zip_Compression_Method;
    last_mod_file_time: u16;
    last_mod_file_date: u16;
    crc_32: u32;
    compressed_size: u32;
    uncompressed_size: u32;
    filename_length: u16;
    extra_field_length: u16;
    file_comment_length: u16;
    disk_number_start: u16;
    internal_file_attributes: u16;
    external_file_attributes: u32 #align 1;
    relative_offset_of_local_header: u32 #align 1;
} #no_padding

// The last record of the file: 22 bytes, then the archive comment.
Zip_End_Of_Central_Directory_Record :: struct {
    SIGNATURE :: 0x06054b50;

    signature: u32 = SIGNATURE;
    disk_number_this: u16;
    disk_number_start: u16;
    total_entries_this_disk: u16;
    total_entries: u16;
    central_directory_size: u32;
    central_directory_offset: u32;
    file_comment_length: u16;
} #no_padding

ZIP_LOCAL_HEADER_SIZE :: size_of(Zip_Local_File_Header);

#assert ZIP_LOCAL_HEADER_SIZE == 30;
#assert size_of(Zip_Central_Directory_Header) == 46;
#assert size_of(Zip_End_Of_Central_Directory_Record) == ZIP_END_OF_CENTRAL_DIRECTORY_RECORD_SIZE;
