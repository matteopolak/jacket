# Text

`Extensions/Text` is one module for UTF-8, searching and everyday string work, replacing `Utf8` and `Byte_Search`.

```jai
#import "Basic";
Text :: #import "Extensions/Text";

main :: () {
    text := "name = Ada, city = London";
    print("% %\n", Text.find(text, #char ","), Text.find(text, "city"));
    print("% %\n", Text.count(text, #char "="), Text.find_any(text, .[#char ",", #char ";"]));

    for Text.split(text, ",",, temp)  print("[%]\n", Text.trim(it));

    value, ok := Text.parse_int("-42");
    print("% %\n", value, ok);
    print("%\n", Text.replace(text, "London", "Paris",, temp));

    finder := Text.make_finder("an");
    banana := "banana";
    at := Text.find(*finder, banana);
    while at >= 0 {
        print("% ", at);
        at = Text.find(*finder, banana, start = at + 1);
    }
    print("\n");
}
```

```text
10 12
2 10
[name = Ada]
[city = London]
-42 true
name = Ada, city = Paris
1 3 
```

`decode`, `encode`, `is_valid`, `is_ascii` and `is_scalar` handle UTF-8 strictly without allocating. `find`, `find_last`, `find_any`, `find_last_any`, `find_not`, `find_last_not`, `find_not_any`, `find_last_not_any` (the first or last byte that is not one of those given), `count`, `make_finder` and `make_byte_set` with `Finder` and `Byte_Set`, `find_pair` and `find_triple` search. `trim`, `trim_start`, `trim_end`, `is_space`, `starts_with`, `ends_with`, `contains` and `equal_fold` trim and test, `split`, `split_lines`, `free_parts` and `join` split and join, `replace`, `repeat`, `lower` and `upper` (ASCII) build, and `parse_int`, `parse_uint`, `format_int` and `format_uint` convert whole numbers in bases 2 to 36, strictly. Results that are pieces of the input are slices of it, new text is allocated with `context.allocator` for the caller to free and `split` and `split_lines` return an array of slices to free with `free_parts`. `enum_from_name(Color, "GREEN")` gives the member of an enum with that name, and takes another spelling per member as its third argument. Unicode case mapping and normalization are in [Unicode](unicode.md), and floating-point parsing and formatting aren't here yet.

## How searching works

Searching does the job of `memchr` and `memmem` on [SIMD](simd.md), is linear in the text even with adversarial needles and returns a position in the whole text or -1; [Regex](regex.md) uses it to skip ahead. Two macros (`forward_search` and `backward_search`) take a mask expression and a scalar test as constant strings, ORing four 16-byte chunks per iteration, picking the hitting one without branching and finishing with single chunks and an overlapping reread; texts of 8 to 15 bytes take two overlapping 8-byte chunks. `Byte_Set` tests a chunk with nibble tables (two lookups and an AND per table pair). Searching backwards, searching for a byte outside the set and sets with more than 8 distinct high nibbles take two pairs, and such sets a scalar loop in `find_pair` and `find_triple`. `make_finder` picks a needle's two rarest bytes (`rarity`), checks both in the vector loop and verifies with `memcmp`, switching to Two-Way, linear in time and constant in space, when candidates keep failing. Byte searches come 16 and 32 bytes wide (the latter compiled with `#target_features "avx2"`), and `Byte_Set` searches come for SSE4.2 and AVX2, with a bit test per byte on an x86 CPU that has neither, since it lacks the table lookup. The first call chooses with `pick_target` ([choosing code by CPU](simd.md#choosing-code-by-cpu)). Compile-time calls use the portable 16-byte code without probing a CPU, so macros inspecting another target's caller `Code` don't reach its feature instructions.

## Credits

The searches do the job of the [memchr](https://github.com/BurntSushi/memchr) crate (Unlicense OR MIT), with Crochemore and Perrin's Two-Way as the substring fallback. See [Third-party material](../third-party.md).
