# Unicode

`Extensions/Unicode` implements NFC, NFD, NFKC and NFKD normalization, the default extended grapheme, word and sentence rules, line breaking and the bidirectional algorithm, for UCD 17.0.0. It follows the [normalization](https://www.unicode.org/reports/tr15/tr15-57.html), [segmentation](https://www.unicode.org/reports/tr29/tr29-47.html), [line breaking](https://www.unicode.org/reports/tr14/) and [bidirectional](https://www.unicode.org/reports/tr9/) specifications.

Locale tailoring, dictionary segmentation, collation, case folding and IDNA are outside this module.

```jai
#import "Basic";
#import "Extensions/Unicode";

builder: String_Builder;
defer free_buffers(*builder);
error := normalize("é", .NFC, *builder);
assert(error.kind == .NONE);
text := builder_to_string(*builder);
defer free(text);
assert(text == "é");

iter := segments("hello world", .WORD);
while true {
    start, end, more := next_segment(*iter);
    if !more break;
    print("%..%\n", start, end); // 0..5, 5..6, 6..11
}
assert(iter.error.kind == .NONE);
```

## Normalizing

`normalize(text, form, *builder)` appends the normalized text to the builder. `is_normalized` checks a text against a form using the form's quick-check bits and canonical ordering, and falls back to exact normalization and comparison for `Maybe` cases.

Normalization appends only after input and output validation, so malformed input and limit errors leave the destination unchanged. A builder allocation failure is reported and can leave partial output. Builder buffers, and strings taken from them, remain yours to free.

Errors contain a kind, a static message and a byte offset, and need no freeing.

### Limits and stream-safe output

`Unicode_Options` defaults to 16 MiB of input and 64 MiB of output. `max_output` bounds both the intermediate decomposed scalar count and the final byte count, excluding bytes already in the builder. Negative limits and invalid enum values return `INVALID_ARGUMENT`.

Ordinary normalization preserves canonical equivalence, including arbitrarily long combining sequences within those limits.

`stream_safe = true` on `normalize` produces UAX #15 Stream-Safe Text Format: before a scalar's NFKD expansion would exceed 30 consecutive nonstarters, it inserts U+034F CGJ. This intentionally changes the text's canonical equivalence. `is_normalized` checks the selected form regardless of `stream_safe`.

## Segmenting

`segments(text, kind)` borrows the input and allocates nothing. `next_segment` returns half-open byte offsets. Check the iterator's `error` after the end of input, because malformed UTF-8 may be detected during lookahead, before the current segment is returned.

- Word segments include whitespace and punctuation.
- Sentence rules include closing punctuation and trailing whitespace. They do not interpret abbreviations semantically.
- `.LINE` segments end where a line may break, after any spaces. The iterator's `mandatory` is true when a segment ends at a hard line break. Scripts written without spaces, such as Thai, break only at spaces, since the module has no dictionary.

```jai
text := "Hello, world!\nBye";
iter := segments(text, .LINE);
while true {
    start, end, more := next_segment(*iter);
    if !more break;
    // "Hello, " then "world!\n" (iter.mandatory is true) then "Bye"
}
```

## Bidirectional text

`bidi_levels(text, direction)` resolves the embedding level of every byte, splitting the text into paragraphs at paragraph separators; free the result with `free`. A line of one paragraph, once you know where it ends, goes to `bidi_runs`, which appends the line's runs in the order they show from left to right. A run with an odd level reads right to left.

```jai
levels, error := bidi_levels("abc \xd7\x90\xd7\x91", .AUTO);
defer free(*levels);
runs: [..] Bidi_Run;
defer array_free(runs);
bidi_runs(levels, 0, levels.text.count, *runs); // 0..4 at level 0, then 4..8 at level 1
```

`bidi_class(cp)` gives a character's class. Mirrored glyphs are the shaper's job.

The line break and bidi table, `layout_data.jai`, comes from the same generator. The conformance tests run `LineBreakTest.txt`, `BidiTest.txt` and `BidiCharacterTest.txt` in full.

## Graphemes

`next_grapheme` accepts a known boundary. `previous_grapheme` backs up to a guaranteed boundary and uses the same forward rules; regional-indicator runs can require context back to their start. Both return an offset and an error.

`Text_Buffer` re-exports these helpers and `grapheme_count`, and UI uses that shared implementation. UI hit testing keeps replacement-byte rendering for malformed text.

## Column width

`code_point_width(cp)` is how many terminal columns a code point takes: 0 for marks, format and control characters, line and paragraph separators and the Hangul vowel and final jamo; 2 for East Asian Wide and Fullwidth characters and emoji with emoji presentation; 1 for everything else (Ambiguous included, as most terminals draw it). Values that are not scalar values take 1, like the replacement character. `string_width(text)` adds them up like `wcswidth`, so a joined emoji sequence or a flag counts every part; it fails on invalid UTF-8 or text over `max_size`. The table, `width_data.jai`, comes from `EastAsianWidth.txt`, the emoji data, `UnicodeData.txt` and the grapheme break property by the same generator, and `width_conformance` recomputes every code point from those files.

## Requirements

The runtime uses `Basic` for builders, arrays and allocation, and `Unicode` for strict UTF-8 decoding and encoding into caller storage. It needs no external runtime libraries.

Table generation and suite extraction use Python's standard library, `tools/toolkit/download.py` through the Regex generator, and the pinned UCD archive. Unicode data notices are in `stdlib/Extensions/Unicode/LICENSE.txt`. Downloads live in the toolkit cache (`XDG_CACHE_HOME`); the suites live under `target/`, or `JACKET_OUTPUT_DIR`.

## Normalization and segmentation cost

- Normalization expands generated recursive decompositions, handles Hangul algorithmically, stably orders combining runs with counting sort, then composes eligible pairs. A disordered run of thousands of marks takes linear work.
- Sentence lookahead is cached, so long whitespace and punctuation runs stay linear.
