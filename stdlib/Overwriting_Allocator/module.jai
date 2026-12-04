// A debugging allocator that fills memory with a recognizable byte on allocation and on free.
//
// [get_overwriting_allocator] wraps another allocator. Use it with `push_allocator` while hunting for code that reads memory before writing it or after freeing it.
//
// ```jai
// allocator := get_overwriting_allocator();
// {
//     push_allocator(allocator);
//     bytes := cast(*u8) alloc(4);
//     assert(bytes[0] == 0xcd);
//     free(bytes);
// }
// deinit_overwriting_allocator(allocator);
// ```

#scope_file
#load "overwriting.jai";
