#scope_file
#import "Debug_Info";
#scope_export

// A set of small non-negative integers kept as 32-bit words, the layout of the present and deleted bit vectors in the PDB hash table.
Word_Bit_Set :: struct {
    WORD_BITS :: 32;

    words: [] u32;
}
