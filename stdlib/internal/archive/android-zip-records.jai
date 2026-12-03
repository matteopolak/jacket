// The fixed-size records of a classic (non-zip64) zip file, with the field names and order of the PKWARE
// ".ZIP File Format Specification", sections 4.3.7, 4.3.12 and 4.3.16. Fields are little-endian and packed.

// How a zip entry's data is stored. Values are the specification's compression method numbers.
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
}

// The version needed to extract a stored or deflated entry: 2.0.
ZIP_VERSION_DEFAULT :: 20;

// Size of a [Zip_Local_File_Header].
ZIP_LOCAL_HEADER_SIZE :: 30;

// Precedes each entry's data, followed by the file name and extra field.
Zip_Local_File_Header :: struct #no_padding {
    SIGNATURE: u32 : 0x04034b50;

    local_file_header_signature: u32 = SIGNATURE;
    version_needed_to_extract: u16;
    general_purpose_bit_flag: u16;
    compression_method: Zip_Compression_Method;
    last_mod_file_time: u16;
    last_mod_file_date: u16;
    crc_32: u32;
    compressed_size: u32;
    uncompressed_size: u32;
    file_name_length: u16;
    extra_field_length: u16;
}

// One entry of the central directory, followed by the file name, extra field and file comment.
Zip_Central_Directory_Header :: struct #no_padding {
    SIGNATURE: u32 : 0x02014b50;

    central_file_header_signature: u32 = SIGNATURE;
    version_made_by: u16;
    version_needed_to_extract: u16;
    general_purpose_bit_flag: u16;
    compression_method: Zip_Compression_Method;
    last_mod_file_time: u16;
    last_mod_file_date: u16;
    crc_32: u32;
    compressed_size: u32;
    uncompressed_size: u32;
    file_name_length: u16;
    extra_field_length: u16;
    file_comment_length: u16;
    disk_number_start: u16;
    internal_file_attributes: u16;
    external_file_attributes: u32;
    relative_offset_of_local_header: u32;
}

// Ends the file, followed by the zip file comment.
Zip_End_Of_Central_Directory_Record :: struct #no_padding {
    SIGNATURE: u32 : 0x06054b50;

    end_of_central_dir_signature: u32 = SIGNATURE;
    number_of_this_disk: u16;
    number_of_the_disk_with_the_start_of_the_central_directory: u16;
    total_number_of_entries_in_the_central_directory_on_this_disk: u16;
    total_number_of_entries_in_the_central_directory: u16;
    size_of_the_central_directory: u32;
    offset_of_start_of_central_directory_with_respect_to_the_starting_disk_number: u32;
    zip_file_comment_length: u16;
}
