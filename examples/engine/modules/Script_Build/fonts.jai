// Packaging the fonts a game uses. The build reads the `Text` components of the project's scenes and
// prefabs, finds each one's font as the game would (the project's font files first, then the installed
// ones; "" is the default font), and checks that its license lets a program carry it. The faces are then
// built into the program (`add_packaged_font` in the generated `register_scripts`), so the game has them
// on any machine and in the browser, where there are no installed fonts. Nothing is downloaded. A font a
// script picks at run time is not seen, so name it in a scene.

// A face to build into the game: what a `Text` asks for, and the font file that answers it.
Packaged_Font :: struct {
    family: string; // as the `Text` names it; "" is the default font
    weight: s64;
    italic: bool;
    file: string; // the font file, absolute
    face_index: int;
}

// The faces the scenes and prefabs under `<project>/assets/` use, in temporary storage. The error is ""
// when every face may be packaged, else it names the font and why, and `file` is the scene or prefab that
// asked for it. A face found nowhere, on a machine with no fonts at all, is left out.
//
// - project: the project folder, which holds `assets/`.
//
// ```jai,no_run
// faces, error, file := packaged_fonts("games/showcase");
// if error.count print("%: %\n", file, error);
// ```
packaged_fonts :: (project: string) -> [] Packaged_Font, error: string, file: string {
    assets, failure := Font_Fs.absolute(Font_Fs.join(project, "assets"));
    if Font_Fs.failed(failure) || !Font_Fs.is_directory(assets) return .[], "", "";

    wanted: [..] Wanted_Face;
    wanted.allocator = temp;
    error, file := find_wanted_faces(assets, *wanted);
    if error.count return .[], error, file;
    if !wanted.count return .[], "", "";

    finder: Face_Finder;

    defer free(*finder);
    finder.assets = assets;

    faces: [..] Packaged_Font;
    faces.allocator = temp;

    for wanted {
        face, found := find_face(*finder, it.family, it.weight, it.italic);
        if !found continue;

        allowed, why := Font_Pack.may_package(face.embedding);
        if !allowed {
            shown := ifx it.family.count then it.family else "the default font";
            return .[], tprint("cannot package the font \"%\" (%, from %): %", shown, face_name(face), face.file, why), it.file;
        }

        array_add(*faces, .{ it.family, it.weight, it.italic, copy_string(face.file,, temp), face.face_index });
    }

    return faces, "", "";
}

// The lines of `register_scripts` that build `faces` into the program: each reads its font file at compile time.
packaged_fonts_code :: (faces: [] Packaged_Font) -> string {
    builder: String_Builder;
    builder.allocator = temp;

    for faces {
        print_to_builder(*builder, "    add_packaged_font(*game.fonts, \"%\", %, %, %, \"%\", #run packaged_font_bytes(\"%\"));\n",
            escaped(it.family), it.weight, it.italic, it.face_index, escaped(Font_Fs.file_name(it.file)), escaped(it.file));
    }

    return builder_to_string(*builder,, temp);
}

// What the code from `packaged_fonts_code` needs beside `register_scripts`.
PACKAGED_FONT_READER :: #string END
#scope_file
Packaged_Font_File :: #import "File";

// A font file's bytes, read while the program compiles.
packaged_font_bytes :: (path: string) -> string {
    data, ok := Packaged_Font_File.read_entire_file(path);
    assert(ok, "cannot read the font file %", path);
    return data;
}
END

#scope_file

Font_Pack :: #import "Extensions/Font";
Font_Json :: #import "Extensions/Json";
Font_Fs :: #import "Extensions/File";
Font_File :: #import "File";
#import "String";

// A family, weight and slant a `Text` asks for, and the first file that asked.
Wanted_Face :: struct {
    family: string;
    weight: s64;
    italic: bool;
    file: string;
}

// Looks faces up as the game does: the project's catalog, then the installed one, loaded when first needed.
Face_Finder :: struct {
    assets: string;
    project: Font_Pack.Font_Catalog;
    installed: Font_Pack.Font_Catalog;
    scanned_installed: bool;
    started: bool;
    has_default: bool;
    default_face: Font_Pack.Font_Face;
}

free :: (finder: *Face_Finder) {
    Font_Pack.free(*finder.project);
    Font_Pack.free(*finder.installed);
    if finder.has_default Font_Pack.free(*finder.default_face);
}

// Every distinct family, weight and slant a `Text` in a scene or prefab under `assets` asks for.
find_wanted_faces :: (assets: string, wanted: *[..] Wanted_Face) -> error: string, file: string {
    entries := Font_Fs.list(assets, .{ recursive = true, skip_hidden_files = true, skip_hidden_directories = true });

    defer Font_Fs.free_entries(entries);

    for entries {
        if !ends_with(it.name, ".scene.json") && !ends_with(it.name, ".prefab") continue;

        path := Font_Fs.join(assets, it.path);
        text, read := Font_File.read_entire_file(path,, temp);

        if !read return "cannot read the file", path;

        root, json_error := Font_Json.from_json(Font_Json.Json_Value, text);

        defer Font_Json.free_json(*root);
        if json_error.kind != .NONE return tprint("not JSON: %", Font_Json.error_text(json_error)), path;

        entities := member(*root, "entities");
        if !entities || entities.kind != .ARRAY continue;

        for *entity: entities.items {
            components := member(entity, "components");
            component := member(components, "Text");

            if !component component = member(components, "Text_Label"); // scenes saved before the rename
            if !component continue;

            face := Wanted_Face.{ weight = 400, file = path };
            family := member(component, "font");

            if family && family.kind == .STRING face.family = family.text;

            weight := member(component, "weight");
            if weight {
                value, ok := Font_Json.as_s64(weight);
                if ok face.weight = value;
            }

            italic := member(component, "italic");
            if italic && italic.kind == .BOOL face.italic = italic.boolean;

            if !seen(wanted.*, face) {
                face.family = copy_string(face.family,, temp);
                face.file = copy_string(face.file,, temp);
                array_add(wanted, face);
            }
        }
    }

    return "", "";
}

// The member `key` of an object; null when `value` is null or is not an object holding it.
member :: (value: *Font_Json.Json_Value, key: string) -> *Font_Json.Json_Value {
    if !value || value.kind != .OBJECT return null;
    return Font_Json.get(value, key);
}

seen :: (wanted: [] Wanted_Face, face: Wanted_Face) -> bool {
    for wanted if it.weight == face.weight && it.italic == face.italic && equal_nocase(it.family, face.family) return true;
    return false;
}

// The face `font_for` would load at run time. A family found nowhere gives the default font, as there.
find_face :: (finder: *Face_Finder, family: string, weight: s64, italic: bool) -> Font_Pack.Font_Face, bool {
    start(finder);

    wanted := family;
    if !wanted.count {
        if weight == 400 && !italic return finder.default_face, finder.has_default;
        wanted = finder.default_face.family;
    }

    face, found := Font_Pack.pick_face(finder.project, wanted, weight, italic);
    if found return face, true;

    if !finder.scanned_installed {
        finder.scanned_installed = true;
        finder.installed = Font_Pack.scan_system_fonts();
    }

    face, found = Font_Pack.pick_face(finder.installed, wanted, weight, italic);
    if found return face, true;

    return finder.default_face, finder.has_default;
}

// Scans the project's fonts and finds the default font, once.
start :: (finder: *Face_Finder) {
    if finder.started return;

    finder.started = true;
    finder.project = Font_Pack.scan_font_folders(.[finder.assets]);

    // The file `load_system_fonts` loads for `.SANS` when the game starts.
    sans := Font_Pack.system_font_files();

    for sans {
        finder.default_face, finder.has_default = Font_Pack.font_info(it);
        if finder.has_default break;
    }
}

face_name :: (face: Font_Pack.Font_Face) -> string {
    if !face.style.count return face.family;
    return tprint("% %", face.family, face.style);
}

equal_nocase :: (a: string, b: string) -> bool {
    if a.count != b.count return false;

    for 0..a.count - 1 {
        x := a[it];
        y := b[it];

        if x >= #char "A" && x <= #char "Z" x += 32;
        if y >= #char "A" && y <= #char "Z" y += 32;
        if x != y return false;
    }

    return true;
}
