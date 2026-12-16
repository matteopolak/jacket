// `#place a;` overlaps the next member with the storage that starts at `a`. It still works, but
// the page's modern spelling is `#overlay(a)`.
#import "Basic";

Shared :: struct {
    a: s32;
    b: s32;

    #place a;
    both: s64;
}

main :: () {
    value: Shared;

    value.a = 5;
    assert(value.both == 5 && size_of(Shared) == 8, "the placed member shares the storage");
}

// test.warning_contains: "`#place` is a deprecated directive"
