// What a font file says about its faces, read from its `name`, `OS/2` and `head` tables (the OpenType
// "sfnt" layout of `.ttf`, `.otf`, `.ttc` and `.otc` files) without FreeType. Names, weight and slant
// follow FreeType's rules, so a face is described the same as when it is loaded; names that are not ASCII
// are decoded as UTF-8 where FreeType would show `?`. Only the few bytes these tables need are read, so
// scanning a folder of large fonts is cheap, and it works at compile time for any target.

#scope_module

// Where a font's bytes come from: a file opened for reading, or bytes already in memory.
Sfnt_Source :: struct {
    data: string;
    stream: *Files.Stream;
    length: int; // of the file behind `stream`
}

// The face `face_index` of a font, and how many faces the file holds. False when it is no sfnt font,
// has no such face, or names no family. The strings of the result are copies; `file` is copied as it is.
describe_sfnt :: (source: *Sfnt_Source, file: string, face_index: int) -> Font_Face, bool {
    header, ok := read_bytes(source, 0, 12);
    if !ok return .{}, false;

    base := 0;
    face_count := 1;
    tag := be32(header, 0);

    if tag == TAG_COLLECTION {
        face_count = be32(header, 8);
        if face_index < 0 || face_index >= face_count return .{}, false;

        offset: string;
        offset, ok = read_bytes(source, 12 + 4 * face_index, 4);
        if !ok return .{}, false;

        base = be32(offset, 0);
        header, ok = read_bytes(source, base, 12);
        if !ok return .{}, false;

        tag = be32(header, 0);
    } else if face_index != 0 {
        return .{}, false;
    }

    if tag != TAG_TRUETYPE && tag != TAG_CFF && tag != TAG_APPLE_TRUETYPE return .{}, false;

    table_count := be16(header, 4);
    records: string;
    records, ok = read_bytes(source, base + 12, table_count * 16);
    if !ok return .{}, false;

    name, os2, head: string;

    for 0..table_count - 1 {
        record := slice_at(records, it * 16, 16);
        table := be32(record, 0);
        target: *string;

        if table == TAG_NAME target = *name;
        else if table == TAG_OS2 target = *os2;
        else if (table == TAG_HEAD || table == TAG_BITMAP_HEAD) && !head.count target = *head;
        else continue;

        bytes, read := read_bytes(source, be32(record, 8), be32(record, 12));
        if read target.* = bytes;
    }

    // FreeType reads OS/2 only when it holds a whole version 0 table.
    has_os2 := os2.count >= 78;
    selection := ifx has_os2 then be16(os2, 62) else 0;

    // A font that says it follows the weight-width-slope model names its family plainly (`fsSelection` bit 8).
    wws := (selection & 0x100) != 0;
    family := ifx wws then "" else name_text(name, NAME_WWS_FAMILY);

    if !family.count family = name_text(name, NAME_TYPOGRAPHIC_FAMILY);
    if !family.count family = name_text(name, NAME_FAMILY);
    if !family.count return .{}, false;

    style := ifx wws then "" else name_text(name, NAME_WWS_SUBFAMILY);
    if !style.count style = name_text(name, NAME_TYPOGRAPHIC_SUBFAMILY);
    if !style.count style = name_text(name, NAME_SUBFAMILY);

    info: Font_Face;
    info.file = copy_string(file);
    info.face_index = face_index;
    info.face_count = max(face_count, 1);
    info.family = copy_string(family);
    info.style = copy_string(style);

    if has_os2 {
        info.italic = (selection & 0x201) != 0; // italic or oblique
        info.weight = be16(os2, 4);
        info.embedding = embedding_from_flags(cast(u16) be16(os2, 8));
    } else {
        mac_style := ifx head.count >= 46 then be16(head, 44) else 0;
        info.italic = (mac_style & 2) != 0;
        info.weight = ifx (mac_style & 1) != 0 then 700 else 400;
        info.embedding.level = .UNKNOWN;
    }

    return info, true;
}

// Describes face `face_index` of the font file at `path`, reading only the tables it needs.
describe_file :: (path: string, face_index: int) -> Font_Face, bool {
    stream, failure := Files.open(path);
    if Files.failed(failure) return .{}, false;

    defer Files.close(*stream);

    length, unsized := Files.size(*stream);
    if Files.failed(unsized) return .{}, false;

    source := Sfnt_Source.{ stream = *stream, length = length };

    return describe_sfnt(*source, path, face_index);
}

TAG_COLLECTION :: 0x74746366; // "ttcf"
TAG_TRUETYPE :: 0x00010000;
TAG_APPLE_TRUETYPE :: 0x74727565; // "true"
TAG_CFF :: 0x4F54544F; // "OTTO"
TAG_NAME :: 0x6E616D65; // "name"
TAG_OS2 :: 0x4F532F32; // "OS/2"
TAG_HEAD :: 0x68656164; // "head"
TAG_BITMAP_HEAD :: 0x62686564; // "bhed"

NAME_FAMILY :: 1;
NAME_SUBFAMILY :: 2;
NAME_TYPOGRAPHIC_FAMILY :: 16;
NAME_TYPOGRAPHIC_SUBFAMILY :: 17;
NAME_WWS_FAMILY :: 21;
NAME_WWS_SUBFAMILY :: 22;

PLATFORM_UNICODE :: 0;
PLATFORM_MACINTOSH :: 1;
PLATFORM_ISO :: 2;
PLATFORM_WINDOWS :: 3;

// `count` bytes at `offset`, in temporary storage for a file; false when the font is shorter.
read_bytes :: (source: *Sfnt_Source, offset: int, count: int) -> string, bool {
    // Both come from the font, so they are checked before any memory is taken for them.
    total := ifx source.stream then source.length else source.data.count;
    if offset < 0 || count < 0 || offset + count > total return "", false;

    if !source.stream return slice_at(source.data, offset, count), true;

    bytes := talloc_string(count);
    got, failure := Files.read_at(source.stream, .{ count, bytes.data }, offset);

    if Files.failed(failure) || got != count return "", false;

    return bytes, true;
}

slice_at :: (s: string, offset: int, count: int) -> string {
    return .{ count, s.data + offset };
}

be16 :: (s: string, at: int) -> int {
    if at + 2 > s.count return 0;
    return ((cast(int) s[at]) << 8) | s[at + 1];
}

be32 :: (s: string, at: int) -> int {
    if at + 4 > s.count return 0;
    return ((cast(int) s[at]) << 24) | ((cast(int) s[at + 1]) << 16) | ((cast(int) s[at + 2]) << 8) | s[at + 3];
}

// The name `id` of a `name` table, as FreeType picks among its languages and platforms: a Windows name (the
// last English one when there is one), else a Macintosh one (English, else Roman), else a Unicode one. In
// temporary storage; "" when there is none.
name_text :: (table: string, id: int) -> string {
    count := be16(table, 2);
    strings := be16(table, 4);

    windows := -1;
    windows_english := false;
    apple_english := -1;
    apple_roman := -1;
    unicode := -1;

    for 0..count - 1 {
        record := 6 + it * 12;
        if record + 12 > table.count break;
        if be16(table, record + 6) != id || be16(table, record + 8) == 0 continue;

        platform := be16(table, record);
        encoding := be16(table, record + 2);
        language := be16(table, record + 4);

        if platform == PLATFORM_UNICODE || platform == PLATFORM_ISO {
            unicode = record;
        } else if platform == PLATFORM_MACINTOSH {
            if language == 0 apple_english = record;
            else if encoding == 0 apple_roman = record;
        } else if platform == PLATFORM_WINDOWS && (encoding == 0 || encoding == 1 || encoding == 10) {
            english := (language & 0x3FF) == 0x009;
            if windows < 0 || english {
                windows = record;
                windows_english = english;
            }
        }
    }

    apple := ifx apple_english >= 0 then apple_english else apple_roman;
    chosen := windows;
    wide := true;

    if windows < 0 || (apple >= 0 && !windows_english) {
        if apple >= 0 {
            chosen = apple;
            wide = false;
        } else if windows < 0 {
            chosen = unicode;
        }
    }

    if chosen < 0 return "";

    length := be16(table, chosen + 8);
    offset := strings + be16(table, chosen + 10);

    if offset + length > table.count return "";

    bytes := slice_at(table, offset, length);

    return ifx wide then utf8_from_utf16(bytes) else latin_text(bytes);
}

// Big-endian UTF-16 as UTF-8, in temporary storage, up to the first NUL. A lone surrogate becomes U+FFFD.
utf8_from_utf16 :: (bytes: string) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    i := 0;
    while i + 1 < bytes.count {
        code := be16(bytes, i);

        i += 2;

        if code == 0 break;

        if code >= 0xD800 && code < 0xDC00 && i + 1 < bytes.count {
            low := be16(bytes, i);

            if low >= 0xDC00 && low < 0xE000 {
                code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                i += 2;
            }
        }

        if code >= 0xD800 && code < 0xE000 code = 0xFFFD;

        append_utf8(*builder, code);
    }

    return builder_to_string(*builder,, temp);
}

// Single-byte Macintosh text as UTF-8, in temporary storage, up to the first NUL; bytes above ASCII are read as Latin-1.
latin_text :: (bytes: string) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    for bytes {
        if it == 0 break;
        append_utf8(*builder, it);
    }

    return builder_to_string(*builder,, temp);
}

append_utf8 :: (builder: *String_Builder, code: int) {
    if code < 0x80 {
        append(builder, cast(u8) code);
    } else if code < 0x800 {
        append(builder, cast(u8) (0xC0 | (code >> 6)));
        append(builder, cast(u8) (0x80 | (code & 0x3F)));
    } else if code < 0x10000 {
        append(builder, cast(u8) (0xE0 | (code >> 12)));
        append(builder, cast(u8) (0x80 | ((code >> 6) & 0x3F)));
        append(builder, cast(u8) (0x80 | (code & 0x3F)));
    } else {
        append(builder, cast(u8) (0xF0 | (code >> 18)));
        append(builder, cast(u8) (0x80 | ((code >> 12) & 0x3F)));
        append(builder, cast(u8) (0x80 | ((code >> 6) & 0x3F)));
        append(builder, cast(u8) (0x80 | (code & 0x3F)));
    }
}
