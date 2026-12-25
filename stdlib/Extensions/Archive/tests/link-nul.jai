// A TAR header's link field ends at the first NUL, so a target holding one is refused before
// anything is written instead of being read back cut short.

// Ours: write_archive refuses a NUL in a link target
#import "Basic";
#import "Extensions/Archive";

main :: () {
    items := Archive_Item.[.{ name = "l", kind = .SYMLINK, link = "a\0b" }];
    _, error := encode_archive(items, .TAR);
    assert(error.kind == .INVALID, "%", error.kind);
}

//= exit 0
