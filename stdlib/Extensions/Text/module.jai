// Text: UTF-8, searching and everyday string work in one module.
//
// Three groups. UTF-8 (`decode`, `encode`, `is_valid`) is strict and never allocates. Searching (`find`, `find_last`,
// `count`, `Finder`, `Byte_Set`) is vectorized, linear in the text, and takes `start` and returns a position in the
// whole text, or -1. The rest is trimming, splitting, joining, replacing, ASCII case, whole-number parsing and
// formatting and `enum_from_name`: results that are pieces of the input are slices of it, and new text is allocated with
// `context.allocator` and freed by the caller.
//
// ```jai
// Text :: #import "Extensions/Text";
//
// line := Text.trim("  width = 42 \n");
// parts := Text.split(line, "=");
// defer Text.free_parts(parts);
// value, ok := Text.parse_int(Text.trim(parts[1]));
// assert(ok && value == 42 && Text.trim(parts[0]) == "width");
// ```
//
// Not here yet: Unicode case mapping and normalization (`Unicode`), and floating-point parsing and formatting.

#scope_file
#import "Basic";

#load "utf8.jai";
#load "search.jai";
#load "strings.jai";
#load "numbers.jai";
#load "enums.jai";
