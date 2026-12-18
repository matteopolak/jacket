// What a font file says about itself, whether a game may ship it, and the fonts installed on the machine.
//
// None of this loads a font into a `Text_System`: `font_info` reads a file, `scan_system_fonts` lists the
// installed families, and `load_font` (in text.jai) makes one usable. Nothing is downloaded.

// How far the font's license lets it be embedded in another program, from the `fsType` field of its OS/2 table.
// When a font sets several levels, the least restrictive one counts.
Embedding_Level :: enum u8 {
    INSTALLABLE; // may be embedded and used permanently
    EDITABLE; // may be embedded; the document may be edited
    PREVIEW_AND_PRINT; // may be embedded only to show or print a document, not in a program
    RESTRICTED; // must not be embedded
    UNKNOWN; // the font has no OS/2 table, so it says nothing
}

// The embedding permission of one font.
//
// - level: how far the license goes.
// - bitmap_only: only the font's bitmaps may be embedded, not its outlines.
// - no_subsetting: the font may be embedded only whole.
Font_Embedding :: struct {
    level: Embedding_Level;
    bitmap_only: bool;
    no_subsetting: bool;
}

// One face of a font file. The strings are owned: release them with `free`.
//
// - file: the font file; "" for a face read from bytes.
// - face_index: which face of the file (a `.ttc` collection holds several).
// - face_count: how many faces the file holds.
// - family: for example "DejaVu Sans".
// - style: for example "Bold Oblique".
// - weight: the OS/2 `usWeightClass`: 400 is regular, 700 is bold.
Font_Face :: struct {
    file: string;
    face_index: int;
    face_count: int;
    family: string;
    style: string;
    weight: int;
    italic: bool;
    embedding: Font_Embedding;
}

// The installed faces of one family, lightest first, upright before italic.
Font_Family :: struct {
    name: string;
    faces: [..] Font_Face;
}

// The fonts found by a scan, by family name.
Font_Catalog :: struct {
    families: [..] Font_Family;
}

// The embedding permission an OS/2 `fsType` value grants.
//
// - fs_type: the `fsType` field of the font's OS/2 table.
//
// ```jai
// assert(embedding_from_flags(0).level == .INSTALLABLE);
// assert(embedding_from_flags(0x8).level == .EDITABLE);
// assert(embedding_from_flags(0x2).level == .RESTRICTED);
// assert(embedding_from_flags(0x100).no_subsetting);
// ```
embedding_from_flags :: (fs_type: u16) -> Font_Embedding {
    embedding: Font_Embedding;

    if fs_type & FT_FSTYPE_EDITABLE_EMBEDDING embedding.level = .EDITABLE;
    else if fs_type & FT_FSTYPE_PREVIEW_AND_PRINT_EMBEDDING embedding.level = .PREVIEW_AND_PRINT;
    else if fs_type & FT_FSTYPE_RESTRICTED_LICENSE_EMBEDDING embedding.level = .RESTRICTED;

    embedding.no_subsetting = (fs_type & FT_FSTYPE_NO_SUBSETTING) != 0;
    embedding.bitmap_only = (fs_type & FT_FSTYPE_BITMAP_EMBEDDING_ONLY) != 0;

    return embedding;
}

// Whether a game may ship the font file, and when it may not, why. The reason is a literal. A font that
// forbids subsetting may be shipped, but whole.
//
// - embedding: the font's permission, from `font_info` or `embedding_from_flags`.
//
// ```jai
// ok, why := may_package(embedding_from_flags(0));
// assert(ok && why == "");
//
// ok, why = may_package(embedding_from_flags(0x4));
// assert(!ok && why.count > 0);
// ```
may_package :: (embedding: Font_Embedding) -> bool, string {
    if embedding.level == .UNKNOWN return false, "the font has no OS/2 table, so its embedding permission is unknown";
    if embedding.level == .RESTRICTED return false, "its license is restricted: the font must not be embedded";
    if embedding.level == .PREVIEW_AND_PRINT return false, "its license allows preview and print only, not embedding in a program";

    if embedding.bitmap_only return false, "its license allows embedding only the font's bitmaps, and text needs the outlines";

    return true, "";
}

// What a font file says about its face `face_index`, read without adding the font to a text system.
// Returns false when the file cannot be read or has no such face. Release the result with `free`.
//
// - path: the font file.
// - face_index: which face of a `.ttc` collection; `face_count` of the result says how many there are.
//
// ```jai,no_run
// info, ok := font_info("fonts/Inter-Regular.ttf");
// assert(ok);
// defer free(*info);
//
// may, why := may_package(info.embedding);
// if !may print("cannot ship % (%)\n", info.family, why);
// ```
font_info :: (path: string, face_index: int = 0) -> Font_Face, bool {
    return describe_file(path, face_index);
}

// `font_info` for a font file already in memory. The bytes are only read; `file` of the result is "".
//
// - data: the font file's bytes.
// - face_index: which face of a `.ttc` collection.
//
// ```jai,no_run
// #import "File";
//
// data := read_entire_file("fonts/Inter-Regular.ttf");
// defer free(data.data);
//
// info, ok := font_info_data(data);
// assert(ok);
// defer free(*info);
// ```
font_info_data :: (data: string, face_index: int = 0) -> Font_Face, bool {
    return describe_data(data, "", face_index);
}

#scope_module

describe_data :: (data: string, file: string, face_index: int) -> Font_Face, bool {
    source := Sfnt_Source.{ data = data };

    return describe_sfnt(*source, file, face_index);
}

#scope_export

// The folders where the platform keeps installed fonts, in temporary storage. Folders that do not exist are listed too.
// A program built for the browser lists every platform's folders, which its compile-time code can read.
//
// ```jai,skip_on(wasm)
// folders := system_font_folders();
// assert(folders.count > 0);
// ```
system_font_folders :: () -> [] string {
    folders: [..] string;
    folders.allocator = temp;

    home := Files.home_directory();

    // Code built for the browser runs on no platform of its own: at compile time it looks where any keeps fonts.
    #if OS == .MACOS || OS == .WASM {
        array_add(*folders, "/System/Library/Fonts");
        array_add(*folders, "/Library/Fonts");
        if home.count array_add(*folders, Files.join(home, "Library/Fonts"));
    }

    #if OS == .WINDOWS || OS == .WASM {
        windows := environment_variable("WINDIR");
        local := environment_variable("LOCALAPPDATA");

        if windows.count array_add(*folders, Files.join(windows, "Fonts"));
        if local.count array_add(*folders, Files.join(local, "Microsoft/Windows/Fonts"));
    }

    #if OS != .MACOS && OS != .WINDOWS {
        array_add(*folders, "/usr/share/fonts");
        array_add(*folders, "/usr/local/share/fonts");

        if home.count {
            array_add(*folders, Files.join(home, ".local/share/fonts"));
            array_add(*folders, Files.join(home, ".fonts"));
        }
    }

    return folders;
}

// The installed font families, from `system_font_folders`. Release the result with `free`.
//
// ```jai,no_run
// fonts := scan_system_fonts();
// defer free(*fonts);
//
// face, found := pick_face(fonts, "Arial", 700);
// ```
scan_system_fonts :: () -> Font_Catalog {
    return scan_font_folders(system_font_folders());
}

// The font families in `folders` and every folder below them: the faces of the `.ttf`, `.otf`, `.ttc` and `.otc`
// files that name a family, read from their tables without loading them. A folder that is missing or unreadable
// is skipped. Families are sorted by name, so the result does not depend on the order of the disk. Release the result with `free`.
//
// - folders: the folders to scan.
//
// ```jai,no_run
// fonts := scan_font_folders(.["assets/fonts"]);
// defer free(*fonts);
// for fonts.families print("% has % faces\n", it.name, it.faces.count);
// ```
scan_font_folders :: (folders: [] string) -> Font_Catalog {
    catalog: Font_Catalog;

    for folder: folders {
        entries, _, _ := Files.list(folder, .{ recursive = true });

        defer Files.free_entries(entries);

        for entry: entries {
            if entry.kind == .DIRECTORY || !is_font_file_name(entry.name) continue;

            add_file_faces(*catalog, Files.join(folder, entry.path));
        }
    }

    sort_catalog(*catalog);

    return catalog;
}

// The face of `family` closest to `weight` and `italic`. Faces of the requested slant come first; among
// them the nearest weight wins, and the lighter one when two are equally near. When the family has no face
// of that slant, the other slant is used. Returns false when no family has that name (compared without
// regard to case). The result borrows its strings from `catalog`.
//
// - catalog: the fonts to choose from.
// - family: the family name.
// - weight: 400 is regular, 700 is bold.
// - italic: whether to prefer an italic face.
//
// ```jai
// catalog: Font_Catalog;
// defer free(*catalog);
//
// face, found := pick_face(catalog, "Nothing Installed");
// assert(!found);
// ```
pick_face :: (catalog: Font_Catalog, family: string, weight: int = 400, italic: bool = false) -> Font_Face, bool {
    for catalog.families {
        if !same_name(it.name, family) continue;

        wanted_slant := false;

        for face: it.faces {
            if face.italic == italic wanted_slant = true;
        }

        best: Font_Face;
        best_distance := -1;

        for face: it.faces {
            if wanted_slant && face.italic != italic continue;

            distance := abs(face.weight - weight);

            if best_distance < 0 || distance < best_distance {
                best = face;
                best_distance = distance;
            }
        }

        return best, true;
    }

    return .{}, false;
}

// Release the face's strings.
//
// ```jai
// face := Font_Face.{ family = copy_string("Family") };
// free(*face);
// ```
free :: (face: *Font_Face) {
    free(face.file.data);
    free(face.family.data);
    free(face.style.data);
    face.* = .{};
}

// Release a catalog and everything in it.
//
// ```jai
// catalog := scan_font_folders(.[]);
// free(*catalog);
// ```
free :: (catalog: *Font_Catalog) {
    for *family: catalog.families {
        for *face: family.faces free(face);

        array_free(family.faces);
        free(family.name.data);
    }

    array_free(catalog.families);
    catalog.* = .{};
}

#scope_module

is_font_file_name :: (name: string) -> bool {
    for extension: string.[".ttf", ".otf", ".ttc", ".otc"] {
        if name.count < extension.count continue;

        tail := string.{ extension.count, name.data + name.count - extension.count };

        if same_name(tail, extension) return true;
    }

    return false;
}

// Equality without regard to ASCII case.
same_name :: (a: string, b: string) -> bool {
    if a.count != b.count return false;

    for 0..a.count - 1 {
        if to_lower(a[it]) != to_lower(b[it]) return false;
    }

    return true;
}

// Adds every face of the font file at `path` to its family in the catalog. A file that is no sfnt font, or names
// no family, adds nothing.
add_file_faces :: (catalog: *Font_Catalog, path: string) {
    count := 1;
    index := 0;

    while index < count {
        info, ok := describe_file(path, index);
        if !ok break;

        count = info.face_count;
        add_face(catalog, info);
        index += 1;
    }
}

add_face :: (catalog: *Font_Catalog, info: Font_Face) {
    for *family: catalog.families {
        if same_name(family.name, info.family) {
            array_add(*family.faces, info);
            return;
        }
    }

    family := array_add(*catalog.families);
    family.name = copy_string(info.family);
    array_add(*family.faces, info);
}

// Families by name, faces by weight, then upright before italic, then file and index, so a scan is the same on every disk.
sort_catalog :: (catalog: *Font_Catalog) {
    for 1..catalog.families.count - 1 {
        i := it;

        while i > 0 && name_before(catalog.families[i].name, catalog.families[i - 1].name) {
            swap(*catalog.families[i], *catalog.families[i - 1]);
            i -= 1;
        }
    }

    for *family: catalog.families {
        for 1..family.faces.count - 1 {
            i := it;

            while i > 0 && face_before(family.faces[i], family.faces[i - 1]) {
                swap(*family.faces[i], *family.faces[i - 1]);
                i -= 1;
            }
        }
    }
}

name_before :: (a: string, b: string) -> bool {
    for 0..min(a.count, b.count) - 1 {
        x := to_lower(a[it]);
        y := to_lower(b[it]);

        if x != y return x < y;
    }

    return a.count < b.count;
}

face_before :: (a: Font_Face, b: Font_Face) -> bool {
    if a.weight != b.weight return a.weight < b.weight;
    if a.italic != b.italic return !a.italic;
    if a.file != b.file return name_before(a.file, b.file);

    return a.face_index < b.face_index;
}

#scope_export
