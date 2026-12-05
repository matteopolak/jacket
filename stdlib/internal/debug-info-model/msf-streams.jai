#scope_file
#import "Debug_Info";
#import "Basic";
#scope_export

// Bit map over the pages of an MSF file; a set bit marks a free page.
// `words` stores 64 pages per word and `word_count` is its length. Only 4096-byte pages are supported.
Free_Page_Bits :: struct {
    PAGES_PER_WORD :: 8 * size_of(u64);
    word_count: u32;
    scan_word: u32;
    page_bytes: s32;
    is_big_msf: bool;
    words: [..] s64;
    fill_word: s64;
}

// A parsed MSF container, the file format that holds a PDB: numbered streams stored in fixed-size pages.
Msf_Container :: struct {
    header: *Msf_Superblock;
    parms: Msf_Geometry;
    stream_table: Stream_Directory;
    free_pages: Free_Page_Bits;
    freed_pages: Free_Page_Bits;
    page_list_stream: Stream_Entry;
    content: string;
}

#scope_module
Page_Number :: u32;

Msf_Superblock :: union {
    pg: Raw_Page;
    data: struct {
        magic: [30] u8;
        page_size: s32;
        active_free_map: Page_Number;
        page_count: Page_Number;
        st: Stored_Stream_Size;
        page_list_root: [2] u32;
    }
}

Raw_Page :: struct {
    bytes: [4096] u8;
}

Stored_Stream_Size :: struct {
    byte_count: s32;
    stream_page_numbers: s32;
}

Msf_Geometry :: struct {
    page_bytes: s32;
    page_bytes_total: u32;
    page_offset_mask: u32;
    free_map_bits: s32;
    growth_pages: s32;
    last_page: Page_Number;
    free_map_pages: Page_Number;
    free_map_first: Page_Number;
    free_map_second: Page_Number;
    first_data_page: Page_Number;
}

Stream_Directory :: struct {
    page_bytes_total: u32;
    stream_infos: [..] Stream_Entry;
}

Stream_Entry :: struct {
    byte_count: s32 = -1;
    stream_page_numbers: [..] Page_Number;
}
