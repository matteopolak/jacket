// A macro is expanded at the call, so it has no symbol to link.
libc :: #library,system "libc";

puts_macro :: (s: *u8) -> s32 #expand #foreign libc "puts";

main :: () {
}
