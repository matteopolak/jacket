# Unicode


## Public declaration inventory

Only names visible through the module’s exported scope are listed. Declarations from conditional branches retain their condition label; implementation-local declarations are omitted. Aggregate fields and enum members are recorded in the dedicated type-shape section.

- `Unicode_Result :: enum`
- `UNI_REPLACEMENT_CHAR :: 0x0000FFFD`
- `UNI_MAX_BMP :: 0x0000FFFF`
- `UNI_MAX_UTF16 :: 0x0010FFFF`
- `UNI_MAX_UTF32 :: 0x7FFFFFFF` (the most a six byte sequence can carry; decoding never returns a value above `UNI_MAX_UTF16`)
- `character_utf8_to_utf32 :: (s: *u8, source_length: s64, $strict := false) -> u32, s64, Unicode_Result`
- `character_utf32_to_utf8 :: (ch: u32, preallocated_string: *string)`
- `character_utf32_to_utf8 :: (ch: u32) -> string`
- `unicode_next_character :: (s: *u8) -> *u8`
- `utf8_next_character :: (s: *string) -> code: u32, success: Unicode_Result`
- `utf8_iter :: (s: *string, body: Code, flags: For_Flags) #expand`
- `trailingBytesForUTF8 :: [256]u8`
- `utf8_inital_byte_mask :: [6]u8`
- `offsetsFromUTF8 : [6] u32 : .[ 0x00000000, 0x00003080, 0x000E2080, 0x03C82080, 0xFA082080, 0x82082080 ]`
- `firstByteMark : [7] u8 : .[ 0x00, 0x00, 0xC0, 0xE0, 0xF0, 0xF8, 0xFC ]`


## Public aggregate shapes and enum values

Each block gives the exported type declaration with its member fields or enum values. Conditional declarations with distinct shapes are shown as separate variants; platform labels describe availability, not source organization.

### `Unicode_Result`

```jai
Unicode_Result :: enum {
    CONVERSION_OK;
    SOURCE_EXHAUSTED;
    SOURCE_ILLEGAL;
}
```

## Public array values and mutability

`trailingBytesForUTF8` is an immutable `[256]u8` constant: indices `0x00..0xBF` contain 0; `0xC0..0xDF` contain 1; `0xE0..0xEF` contain 2; `0xF0..0xF7` contain 3; `0xF8..0xFB` contain 4; and `0xFC..0xFF` contain 5. `utf8_inital_byte_mask` is the immutable `[6]u8` value `[0x7F, 0x1F, 0x0F, 0x07, 0x03, 0x01]`.

`offsetsFromUTF8` and `firstByteMark` are typed initialized constants (the declarations use `: Type : initializer`), with values `[0x00000000, 0x00003080, 0x000E2080, 0x03C82080, 0xFA082080, 0x82082080]` and `[0x00, 0x00, 0xC0, 0xE0, 0xF0, 0xF8, 0xFC]` respectively. Encoding consults `firstByteMark`; decoding keeps only the payload bits of each byte (the lead byte masked by its sequence length, each continuation byte's low six bits), so `offsetsFromUTF8` is informational. These lookup tables are not caller-mutable storage.
## Behavioral contract

UTF-8 decoding returns a code point, consumed byte count, and `Unicode_Result`. Bytes that don't start a well-formed character (RFC 3629) are `SOURCE_ILLEGAL` with U+FFFD in both modes. The consumed count is the longest start of a well-formed character, at least one byte, so decoding resumes at the first byte that broke it: the Unicode Standard's maximal-subpart practice, as in Rust's `String::from_utf8_lossy`, Python's `errors="replace"` and the WHATWG decoder. Only `0xC2` to `0xF4` start a character, and the second byte's range rules out overlong forms (`0xE0`, `0xF0`), surrogates (`0xED`) and values above U+10FFFF (`0xF4`), so each of those fails after one byte: `E0 80 80` is three replacements. `strict` no longer changes the result. If the input ends before the expected sequence length and the bytes present are fine, the decoder returns `SOURCE_EXHAUSTED`, U+FFFD, and consumes all remaining input bytes.

`utf8_next_character` calls the decoder in its non-strict default mode, then advances `s.data` and reduces `s.count` by exactly the returned byte count regardless of status. Consequently an incomplete trailing sequence is replaced and consumes the entire remainder. This helper returns zero consumed bytes only for an empty string; callers must use the status.

`utf8_iter` explicitly decodes strictly: on any non-OK status it logs an error and stops without yielding a replacement element. It supports forward and reverse traversal, but rejects pointer iteration. Forward `it_index` starts at zero; reverse iteration does not compute an index and sets it to -1. A stray continuation byte is invalid like any other malformation; going backwards, stray bytes after the last character are reported first. For valid text, reverse iteration gives the forward elements last first. Encoding writes U+FFFD in place of a surrogate or a value above U+10FFFF. It writes into caller storage with at least four bytes available or allocates a four-byte buffer and returns a shorter view. Depends on `Basic` allocation and compiler custom-iterator expansion.
