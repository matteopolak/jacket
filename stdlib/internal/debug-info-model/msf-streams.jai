#scope_file
#import "Debug_Info";
#import "Basic";
#scope_export

// A bit map of the pages of an MSF file; a set bit means the page is free.
//
// `rgw` holds 64 pages per word and `iwMac` is its length. Only 4096-byte pages are supported.
Free_Page_Map :: struct {
    BPW :: 8 * size_of(u64);
    iwMac: u32;
    iwRover: u32;
    cbPg: s32;
    fBigMsf: bool;
    rgw: [..] s64;
    wFill: s64;
}

// A parsed MSF container, the file format PDB files are stored in: a set of numbered streams over fixed-size pages.
Dbg_Msf :: struct {
    header: *Msf_Header_Big;
    parms: Msf_Parms;
    stream_table: Stream_Table;
    fpm: Free_Page_Map;
    fpm_freed: Free_Page_Map;
    siPnList: Stream_Info;
    content: string;
}

#scope_module
UPN :: u32;

Msf_Header_Big :: union {
    pg: Pg;
    data: struct {
        magic: [30] u8;
        page_size: s32;
        valid_fpm_page_no: UPN;
        page_count: UPN;
        st: Stream_Info_Persist;
        mpspnpnSt: [2] u32;
    }
}

Pg :: struct {
    rgb: [4096] u8;
}

Stream_Info_Persist :: struct {
    byte_count: s32;
    stream_page_numbers: s32;
}

Msf_Parms :: struct {
    cbPg: s32;
    page_size_in_bytes: u32;
    mask_cb_pg_mod: u32;
    cbitsFpm: s32;
    cpgFileGrowth: s32;
    pnMax: UPN;
    cpnFpm: UPN;
    pnFpm0: UPN;
    pnFpm1: UPN;
    pnDataMin: UPN;
}

Stream_Table :: struct {
    page_size_in_bytes: u32;
    stream_infos: [..] Stream_Info;
}

Stream_Info :: struct {
    byte_count: s32 = -1;
    stream_page_numbers: [..] UPN;
}
