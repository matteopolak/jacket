#scope_file
#import "Debug_Info";
#scope_export

// A set of small non-negative integers stored as 32-bit words, as the PDB hash table stores its present and deleted bit vectors.
Dbg_Int_Set :: struct {
    BPW :: 32;

    words: [] u32;
}
