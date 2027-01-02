# Text

`Extensions/Text` covers UTF-8, searching and everyday string work such as trimming, splitting and parsing whole numbers. It replaces `Utf8` and `Byte_Search`, searches with [vector instructions](simd.md) and runs on every target.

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

## What to expect

`find` and its relatives return a position in the whole text, or -1, and stay linear on hostile input. To look for the same needle many times, make a `Finder` once with `make_finder`, and for the same set of bytes a `Byte_Set` with `make_byte_set`.

Results that are pieces of the input are slices of it. New text, such as the result of `replace`, `join` or `lower`, is allocated with `context.allocator` for you to free. `split` and `split_lines` return an array of slices, which `free_parts` frees.

UTF-8 is handled strictly: `decode`, `encode`, `is_valid`, `is_ascii` and `is_scalar` allocate nothing. `lower` and `upper` change ASCII only, so use [Unicode](unicode.md) for full case mapping and normalization. `parse_int`, `parse_uint`, `format_int` and `format_uint` handle bases 2 to 36 and reject anything that isn't exactly a number. There's no floating-point parsing here. `enum_from_name(Color, "GREEN")` gives the member of an enum with that name.

## Credits

The searches follow the [memchr](https://github.com/BurntSushi/memchr) crate (Unlicense OR MIT). See [Third-party material](../third-party.md).
