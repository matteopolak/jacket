# Unicode

`Extensions/Unicode` does NFC, NFD, NFKC and NFKD normalization, the default extended grapheme, word and sentence rules, line breaking and the bidirectional algorithm, for UCD 17.0.0, following [normalization](https://www.unicode.org/reports/tr15/tr15-57.html), [segmentation](https://www.unicode.org/reports/tr29/tr29-47.html), [line breaking](https://www.unicode.org/reports/tr14/) and [bidirectional text](https://www.unicode.org/reports/tr9/). Locale tailoring, dictionary segmentation, collation, case folding and IDNA are outside it.

```jai
#import "Basic";
#import "String";
#import "Extensions/Unicode";

main :: () {
    builder: String_Builder;
    defer free_buffers(*builder);
    error := normalize("e\u0301", .NFC, *builder);    // e followed by a combining acute
    text := builder_to_string(*builder);
    defer free(text);
    print("% % bytes\n", error.kind, text.count);

    words := segments("hello world", .WORD);
    while true {
        start, end, more := next_segment(*words);
        if !more break;
        print("%..% ", start, end);
    }
    print("\n");

    sentence := "Hello, world!\nBye";
    lines := segments(sentence, .LINE);
    while true {
        start, end, more := next_segment(*lines);
        if !more break;
        piece := trim_right(string.{ end - start, sentence.data + start });
        print("[%]% ", piece, ifx lines.mandatory then "!" else "");
    }
    print("\n");

    levels := bidi_levels("abc \xd7\x90\xd7\x91", .AUTO);
    defer free(*levels);
    runs: [..] Bidi_Run;
    defer array_free(runs);
    bidi_runs(levels, 0, levels.text.count, *runs);
    for runs  print("%..% level %\n", it.start, it.end, it.level);

    width, problem := string_width("a\u4f60");
    print("% %\n", width, problem.kind);
}
```

```text
NONE 2 bytes
0..5 5..6 6..11 
[Hello,] [world!]! [Bye] 
0..4 level 0
4..8 level 1
3 NONE
```

## Normalizing

`normalize(text, form, *builder)` appends the result, only after validating input and output, so malformed input and limits leave the builder unchanged, though a failed builder allocation can leave partial output. `is_normalized` checks the form's quick-check bits and canonical ordering and normalizes and compares only for `Maybe` cases. The builder's buffers and strings taken from them are yours to free, and errors are a kind, a static message and a byte offset that need no freeing.

`Unicode_Options` defaults to 16 MiB of input and 64 MiB of output, `max_output` bounding both the decomposed scalar count and the final bytes, excluding what's already in the builder, and negative limits or bad enum values give `INVALID_ARGUMENT`. Normalization preserves canonical equivalence, long combining sequences included, within those limits. `stream_safe = true` produces UAX #15 Stream-Safe Text Format by inserting U+034F CGJ before a scalar's NFKD expansion would exceed 30 consecutive nonstarters, which changes canonical equivalence on purpose.

## Segmenting and bidirectional text

`segments(text, kind)` borrows the input and allocates nothing, and `next_segment` returns half-open byte offsets. Check the iterator's `error` after the end, since malformed UTF-8 may be found in lookahead. Word segments include spaces and punctuation; sentences include closing punctuation and trailing space without interpreting abbreviations; and `.LINE` segments end where a line may break, after any spaces, with `mandatory` true at a hard break. Scripts written without spaces, such as Thai, break only at spaces, there being no dictionary.

`bidi_levels(text, direction)` resolves the embedding level of every byte, splitting paragraphs at separators, and you free the result. A line of one paragraph, once you know where it ends, goes to `bidi_runs`, which appends its runs in the order they show from left to right, odd levels reading right to left. `bidi_class(cp)` gives a character's class, and mirroring glyphs is the shaper's job. `layout_data.jai` comes from the table generator, and the tests run `LineBreakTest.txt`, `BidiTest.txt` and `BidiCharacterTest.txt` in full.

## Graphemes and width

`next_grapheme` takes a known boundary and `previous_grapheme` backs up to a guaranteed one and uses the forward rules, regional indicator runs needing context back to their start; both return an offset and an error. [Text_Buffer](text-buffer.md) re-exports them with `grapheme_count`, which UI shares, hit testing keeping replacement bytes for malformed text.

`code_point_width(cp)` is a code point's terminal columns: 0 for marks, format and control characters, line and paragraph separators and Hangul vowel and final jamo, 2 for East Asian Wide and Fullwidth and emoji presented as emoji, and 1 for the rest, ambiguous ones included as most terminals draw them, and 1 for non-scalar values. `string_width` sums them like `wcswidth`, so every part of a joined emoji or flag counts, and fails on invalid UTF-8 or text over `max_size`. `width_data.jai` is generated from `EastAsianWidth.txt`, the emoji data, `UnicodeData.txt` and the grapheme break property, and `width_conformance` recomputes every code point from those.

## Cost and requirements

Normalizing expands generated recursive decompositions, handles Hangul algorithmically, orders combining runs stably by counting sort and composes eligible pairs, so a disordered run of thousands of marks is linear, and sentence lookahead is cached, so long runs of spaces and punctuation are too. The runtime uses `Basic` and `Unicode` (strict UTF-8 into your storage) and no external libraries. Generating the tables and extracting the suites use Python's standard library, `tools/toolkit/download.py` through the Regex generator and the pinned UCD archive, downloads going to the toolkit cache (`XDG_CACHE_HOME`) and suites under `target/` or `JACKET_OUTPUT_DIR`. Data notices are in `stdlib/Extensions/Unicode/LICENSE.txt`.
