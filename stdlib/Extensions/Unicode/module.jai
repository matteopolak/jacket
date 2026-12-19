// Unicode normalization and text boundaries (UCD 17.0.0).
//
// - [normalize] and [is_normalized] for the four normalization forms.
// - [code_point_width] and [string_width] for the terminal columns text takes.
// - [segments] and [next_segment] for grapheme cluster, word and sentence boundaries and line break
//   opportunities (UAX #14), with
//   [next_grapheme], [previous_grapheme] and [grapheme_count] for moving a cursor by characters.
// - [bidi_levels] and [bidi_runs] for the order of bidirectional text (UAX #9).
//
// ```jai
// count, error := grapheme_count("e\xcc\x81te\xcc\x81");
// assert(error.kind == .NONE && count == 3);
//
// builder: String_Builder;
// normalize("e\xcc\x81te\xcc\x81", .NFC, *builder);
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "\xc3\xa9t\xc3\xa9");
// ```
//
// Offsets are bytes, and every procedure borrows its input. Nothing allocates except `normalize` and
// `bidi_runs`, which append to the caller's builder or array, and `bidi_levels`. Inputs and outputs
// are bounded by [Unicode_Options]; error messages are static.

// A Unicode normalization form: canonical composition (`NFC`) or decomposition (`NFD`), or the
// compatibility variants (`NFKC`, `NFKD`).
Normalization_Form :: enum u8 {
    NFC;
    NFD;
    NFKC;
    NFKD;
}

// Why a text operation failed.
//
// - `INVALID_UTF8`: the input is not valid UTF-8.
// - `LIMIT`: an input or output limit from [Unicode_Options] was exceeded.
// - `INVALID_ARGUMENT`: a bad form, kind, offset or negative limit.
// - `ALLOCATION`: the builder could not grow.
Unicode_Error_Kind :: enum u8 {
    NONE;
    INVALID_UTF8;
    LIMIT;
    INVALID_ARGUMENT;
    ALLOCATION;
}

// The outcome of a text operation; `kind` is `.NONE` on success. `message` is static and `offset` is
// the byte offset of the problem.
Unicode_Error :: struct {
    kind: Unicode_Error_Kind;
    message: string;
    offset: int;
}

// Limits for normalization and segmentation. Exceeding one fails with `.LIMIT`; a negative one with
// `.INVALID_ARGUMENT`.
Unicode_Options :: struct {
    max_size := 16 * 1024 * 1024; // input bytes
    max_output := 64 * 1024 * 1024; // output bytes
    stream_safe := false; // Insert CGJ before an NFKD nonstarter sequence would exceed 30.
}

// Appends `text` in normalization form `form` to `builder`. Invalid UTF-8, a limit error or a bad
// argument leaves the builder unchanged; see [is_normalized] to check without allocating.
//
// ```jai
// builder: String_Builder;
// assert(normalize("e\xcc\x81", .NFC, *builder).kind == .NONE);
// text := builder_to_string(*builder);
// defer free(text);
// assert(text == "\xc3\xa9");
// ```
normalize :: (text: string, form: Normalization_Form, builder: *String_Builder, options: Unicode_Options = .{}) -> Unicode_Error {
    error := arguments_error(text, form, options);
    if error.kind != .NONE return error;

    codes: [..] u32;

    defer array_free(codes);
    scratch: [..] u32;

    defer array_free(scratch);
    at := 0;
    nonstarters := 0;

    while at < text.count {
        cp, size, valid := decode(text, at);
        if !valid return .{ .INVALID_UTF8, "invalid UTF-8", at };

        if options.stream_safe {
            expanded: [3] u32;
            sequence := decomposition(cp, true, *expanded);
            leading := 0;
            trailing := 0;

            for sequence {
                if (property(it) & 255) == 0 break;
                leading += 1;
            }

            for sequence {
                if (property(it) & 255) == 0 trailing = 0;
                else trailing += 1;
            }

            if nonstarters + leading > 30 {
                if codes.count >= options.max_output return .{ .LIMIT, "output limit exceeded", at };
                array_add(*codes, 0x034F);
                nonstarters = 0;
            }

            if leading == sequence.count nonstarters += leading;
            else nonstarters = trailing;
        }

        hangul: [3] u32;
        sequence := decomposition(cp, form == .NFKC || form == .NFKD, *hangul);

        if sequence.count > options.max_output - codes.count return .{ .LIMIT, "output limit exceeded", at };
        for sequence array_add(*codes, it);

        at += size;
    }

    // Counting sort only disordered runs: stable, linear even for adversarial combining sequences.
    begin := 0;
    while begin < codes.count {
        if (property(codes[begin]) & 255) == 0 {
            begin += 1;
            continue;
        }

        end := begin;
        previous: u32 = 0;
        disordered := false;

        while end < codes.count {
            ccc := property(codes[end]) & 255;
            if ccc == 0 break;
            if ccc < previous disordered = true;

            previous = ccc;
            end += 1;
        }

        if disordered {
            counts: [256] int;
            for i: begin..end - 1 counts[property(codes[i]) & 255] += 1;

            total := 0;

            for *counts {
                count := it.*;
                it.* = total;
                total += count;
            }

            array_resize(*scratch, end - begin);

            for i: begin..end - 1 {
                ccc := property(codes[i]) & 255;
                scratch[counts[ccc]] = codes[i];
                counts[ccc] += 1;
            }

            for scratch codes[begin + it_index] = it;
        }

        begin = end;
    }

    if form == .NFC || form == .NFKC {
        starter := -1;
        previous: u32 = 0;
        out := 0;

        for codes {
            ccc := property(it) & 255;
            composite: u32;

            if starter >= 0 && (previous == 0 || previous < ccc) composite = compose(codes[starter], it);

            if composite != 0 {
                codes[starter] = composite;
            } else {
                if ccc == 0 starter = out;
                previous = ccc;
                codes[out] = it;
                out += 1;
            }
        }

        codes.count = out;
    }

    bytes := 0;

    for codes {
        bytes += utf8_size(it);
        if bytes > options.max_output return .{ .LIMIT, "output limit exceeded", text.count };
    }

    for codes {
        buffer: [4] u8;
        encoded := string.{ 4, buffer.data };
        character_utf32_to_utf8(it, *encoded);
        append(builder, encoded);
    }

    if builder.failed return .{ .ALLOCATION, "builder allocation failed", text.count };

    return .{};
}

// Reports whether `text` is already in form `form`. Most text is answered from the quick-check
// tables without allocating; text they cannot decide is normalized into temporary storage and
// compared.
//
// ```jai
// yes, error := is_normalized("\xc3\xa9", .NFC);
// assert(yes && error.kind == .NONE);
// yes, error = is_normalized("e\xcc\x81", .NFC);
// assert(!yes);
// ```
is_normalized :: (text: string, form: Normalization_Form, options: Unicode_Options = .{}) -> bool, Unicode_Error {
    error := arguments_error(text, form, options);
    if error.kind != .NONE return false, error;

    at := 0;
    previous: u32;
    maybe := false;
    yes := true;

    while at < text.count {
        cp, size, valid := decode(text, at);
        if !valid return false, .{ .INVALID_UTF8, "invalid UTF-8", at };

        p := property(cp);
        ccc := p & 255;
        qc := (p >> (24 + 2 * cast(u32) form)) & 3;

        if qc == 1 || (ccc != 0 && previous > ccc) yes = false;
        if qc == 2 maybe = true;

        previous = ccc;
        at += size;
    }

    if yes && maybe {
        b: String_Builder;

        defer free_buffers(*b);
        standard := options;
        standard.stream_safe = false;
        error = normalize(text, form, *b, standard);
        if error.kind != .NONE return false, error;

        normalized := builder_to_string(*b);

        defer free(normalized);
        yes = normalized == text;
    }

    return yes, .{};
}

// The number of terminal columns code point `cp` takes: 0, 1 or 2.
//
// - 0: combining and enclosing marks, format characters such as the zero width space and joiner,
//   control characters, line and paragraph separators, and the Hangul vowel and final jamo that
//   join the syllable before them.
// - 2: East Asian Wide and Fullwidth characters and emoji with emoji presentation.
// - 1: everything else, including East Asian Ambiguous characters, the soft hyphen, private use,
//   unassigned code points, and values that are not Unicode scalar values.
//
// The table is generated from the Unicode data files by `tools/generators/gen_unicode.py`.
//
// ```jai
// assert(code_point_width(0x41) == 1);
// assert(code_point_width(0x4e2d) == 2);
// assert(code_point_width(0x301) == 0);
// ```
code_point_width :: (cp: u32) -> s32 {
    if cp > 0x10FFFF || (cp >= 0xD800 && cp <= 0xDFFF) return 1;

    return width_values[cast(int) width_index[cp >> 8] * 256 + (cp & 255)];
}

// The number of terminal columns `text` takes: the sum of [code_point_width] over its code points,
// as the C library's `wcswidth` counts. A joined emoji sequence or a flag therefore counts each of
// its parts. Invalid UTF-8 fails with `.INVALID_UTF8` and the offset of the bad byte; text longer
// than `options.max_size` fails with `.LIMIT`. Nothing allocates.
//
// ```jai
// width, error := string_width("a\xe4\xb8\xadb");
// assert(width == 4 && error.kind == .NONE);
// ```
string_width :: (text: string, options: Unicode_Options = .{}) -> s64, Unicode_Error {
    if options.max_size < 0 return 0, .{ .INVALID_ARGUMENT, "negative limit", 0 };
    if text.count > options.max_size return 0, .{ .LIMIT, "input limit exceeded", 0 };

    total: s64;
    at := 0;

    while at < text.count {
        cp, size, valid := decode(text, at);
        if !valid return 0, .{ .INVALID_UTF8, "invalid UTF-8", at };

        total += code_point_width(cp);
        at += size;
    }

    return total, .{};
}

#load "segmentation.jai";
#load "line_break.jai";
#load "bidi.jai";
#load "layout_data.jai";
#load "properties_data.jai";
#load "width_data.jai";
#load "normalization_data.jai";

#scope_module
#import "Basic";
#import "Unicode";

property :: inline (cp: u32) -> u32 {
    return properties_values[cast(int) properties_index[cp >> 8] * 256 + (cp & 255)];
}

decode :: (text: string, at: int) -> u32, int, bool {
    // Text is mostly one to three bytes to a character, which need no validation beyond the ranges of their
    // continuation bytes; the full decoder takes everything else.
    left := text.count - at;

    if left > 0 && at >= 0 {
        p := text.data + at;
        lead := p[0];

        if lead < 0x80 return lead, 1, true;

        if lead < 0xE0 {
            if lead >= 0xC2 && left >= 2 && (p[1] & 0xC0) == 0x80 {
                return ((cast(u32) (lead & 0x1F)) << 6) | (p[1] & 0x3F), 2, true;
            }
        } else if lead < 0xF0 && left >= 3 {
            // The second byte's range rules out overlong forms (after 0xE0) and surrogates (after 0xED).
            second := p[1];
            low: u8 = ifx lead == 0xE0 then 0xA0 else 0x80;
            high: u8 = ifx lead == 0xED then 0x9F else 0xBF;

            if second >= low && second <= high && (p[2] & 0xC0) == 0x80 {
                return ((cast(u32) (lead & 0x0F)) << 12) | ((cast(u32) (second & 0x3F)) << 6) | (p[2] & 0x3F), 3, true;
            }
        }
    }

    cp, size, status := character_utf8_to_utf32(text.data + at, left, true);

    return cp, size, status == .CONVERSION_OK;
}

utf8_size :: (cp: u32) -> int {
    if cp < 0x80 return 1;
    if cp < 0x800 return 2;
    if cp < 0x10000 return 3;
    return 4;
}

arguments_error :: (text: string, form: Normalization_Form, options: Unicode_Options) -> Unicode_Error {
    if cast(int) form > 3 return .{ .INVALID_ARGUMENT, "invalid normalization form", 0 };
    if options.max_size < 0 || options.max_output < 0 return .{ .INVALID_ARGUMENT, "negative limit", 0 };
    if text.count > options.max_size return .{ .LIMIT, "input limit exceeded", 0 };
    return .{};
}

decomposition :: (cp: u32, compat: bool, buffer: *[3] u32) -> [] u32 {
    scalars := cast(*u32) buffer;

    if cp >= 0xAC00 && cp <= 0xD7A3 {
        n := cp - 0xAC00;

        scalars[0] = 0x1100 + n / 588;
        scalars[1] = 0x1161 + (n % 588) / 28;
        scalars[2] = 0x11A7 + n % 28;

        return .{ ifx n % 28 == 0 then 2 else 3, scalars };
    }

    entry: u32;
    if compat entry = compatibility_values[cast(int) compatibility_index[cp >> 8] * 256 + (cp & 255)];
    else entry = canonical_values[cast(int) canonical_index[cp >> 8] * 256 + (cp & 255)];

    if entry == 0 {
        scalars[0] = cp;
        return .{ 1, scalars };
    }

    return .{ cast(int) (entry >> 24), decompositions.data + (entry & 0xFFFFFF) };
}

compose :: (a: u32, b: u32) -> u32 {
    if a >= 0x1100 && a <= 0x1112 && b >= 0x1161 && b <= 0x1175 return 0xAC00 + (a - 0x1100) * 588 + (b - 0x1161) * 28;
    if a >= 0xAC00 && a <= 0xD7A3 && (a - 0xAC00) % 28 == 0 && b >= 0x11A8 && b <= 0x11C2 return a + b - 0x11A7;

    key := ((cast(u64) a) << 21) | (cast(u64) b);
    lo := 0;
    hi := composition_keys.count;

    while lo < hi {
        mid := lo + (hi - lo) / 2;
        if composition_keys[mid] < key lo = mid + 1;
        else hi = mid;
    }

    if lo < composition_keys.count && composition_keys[lo] == key return composition_values[lo];

    return 0;
}
