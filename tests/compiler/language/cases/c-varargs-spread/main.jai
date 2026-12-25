// Ours: a spread through a procedure value once passed the view itself to C.
#import "Basic";

libc :: #library,system "libc";
printf :: (format: *u8, args: ..Any) -> s32 #foreign libc;

main :: () {
    values := int.[1, 2];
    say := printf;
    say("%d %d\n".data, ..values);
}
