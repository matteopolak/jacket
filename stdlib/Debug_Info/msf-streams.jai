// Returns whether `pn` is below the page count in the header of `msf`.
// Sources: [@valigo-2024-12-26-metaprogramming-jai-implementing-odins-else-jai, 3:57:38]
is_valid_page_number :: (msf: Dbg_Msf, pn: UPN) -> bool {
    if !msf.header return false;
    // jailint: allow(union_read): the header page is both raw bytes and these fields.
    return pn < msf.header.data.page_count;
}

#scope_file
#import "Basic";

#scope_module

#scope_file
UPN :: u32;

#scope_file
#import "internal/debug-info-model";
