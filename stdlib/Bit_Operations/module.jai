// Byte swapping, bit scans and population count for integers of any size.
//
// ```jai
// assert(popcount(cast(u32) 0b1011) == 3);
// assert(byte_swap(cast(u16) 0x0102) == 0x0201);
// ```

#scope_file
#load "bits.jai";
