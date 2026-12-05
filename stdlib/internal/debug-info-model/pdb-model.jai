#scope_file
#import "Debug_Info";
#scope_export

// A set of small non-negative integers kept as 32-bit words, the layout of the present and deleted bit vectors in the PDB hash table.
Dbg_Int_Set :: struct {
    BPW :: 32;

    words: [] u32;
}
