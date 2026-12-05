// Pointers stored as a small offset from their own address, so a block of memory that holds them can be written to a file or moved and still make sense.
//
// - [Relative_Pointer] holds one pointer and [decode] reads it.
// - [Relative_String] holds a string the same way.
//
// ```jai
// Node :: struct {
//     next: Relative_Pointer(s16, u8);
//     value: u8;
// }
//
// nodes: [2] Node;
// assert(decode(*nodes[0].next) == null);
// ```

#scope_file
#load "relative-pointers.jai";
