// A debugging allocator that turns writes after free and buffer overruns into immediate crashes by giving each allocation its own pages. Freed pages stay readable, mapped and resident, so memory use grows with every allocation and a long run can use it all up.
//
// Make one with [get_unmapping_allocator] and use it with `push_allocator` around the code you suspect. Needs a system with virtual memory: macOS, Linux, Android or Windows.
//
// ```jai
// allocator := get_unmapping_allocator();
// {
//     push_allocator(allocator);
//     bytes := cast(*u8) alloc(8);
//     bytes[7] = 1;
//     free(bytes);
// }
// deinit_unmapping_allocator(allocator);
// ```

// test: skip_on(.WASM, reason = "needs virtual-memory unmapping, which wasm lacks")

#assert OS == .MACOS || OS == .IOS || OS == .LINUX || OS == .ANDROID || OS == .WINDOWS;

#scope_file
#load "unmapping.jai";
