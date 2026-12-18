// test: only(.LINUX,.MACOS)
// A program that imports both Socket and POSIX names `in6addr_any` and `in6addr_loopback` once, and both
// names reach the same storage.
// Ours: socket binding over the POSIX and Windows headers
#import "Basic";
#import "Socket";
#import "POSIX";

main :: () {
    assert(*in6addr_any != *in6addr_loopback);
    assert(size_of(type_of(in6addr_any)) == 16);
}
//= exit 0
