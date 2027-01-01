// jacket.toml schema adaptation and ignore globs. The typed TOML layer validates whole files.
#scope_module

resolved_case_indent :: (config: Format_Config) -> int {
    if config.case_indent < 0 return config.indent_width;
    return config.case_indent;
}

resolved_case_body_indent :: (config: Format_Config) -> int {
    if config.case_body_indent < 0 return config.indent_width;
    return config.case_body_indent;
}

// The tables of a jacket.toml this module reads. Other tables are validated as TOML and
// ignored; the settings and their messages are the `@Toml` notes of Format_Config.
Config_File :: struct {
    format: Config_Section; @Toml(default, message="format must be a table")
    doc: Config_Doc; @Toml(default, message="doc must be a table")
}

Config_Doc :: struct {
    format: Config_Doc_Section; @Toml(default, message="doc.format must be a table")
}

// `[format]`: the settings plus every key the formatter does not know, in file order.
Config_Section :: struct {
    settings: Format_Config; @Toml(flatten, default)
    unknown: [..] Toml.Toml_Unknown; @Toml(unknown)
}

// `[doc.format]` keeps each key with its text as written; only the keys of DOC_FORMAT_KEYS are
// settings, and they are checked below against the same schema as `[format]`.
Config_Doc_Section :: struct {
    unknown: [..] Toml.Toml_Unknown; @Toml(unknown)
}

// Validates the whole file once and reads `[format]` and `[doc.format]`. `[doc.format]` values
// keep their source text (a later pass applies them to code blocks), so they are checked here
// but stored raw.
parse_config_into :: (text: string, config: *Format_Config) -> Format_Error {
    file, error := Toml.from_toml(Config_File, text);

    if error.kind != .NONE return .{ kind = .CONFIG, message = error.message, line = error.line };

    defer Toml.free_toml(*file);

    // Both tables are read in file order; the first unknown key is an error.
    format := file.format.unknown;
    docs := file.doc.format.unknown;
    next_format := 0;
    next_docs := 0;

    while next_format < format.count || next_docs < docs.count {
        take_format := next_docs >= docs.count || (next_format < format.count && format[next_format].start < docs[next_docs].start);

        if take_format {
            entry := format[next_format];
            next_format += 1;

            return .{ kind = .CONFIG, message = unknown_setting_message(ifx entry.header then tprint("format.%", entry.path) else entry.path), line = config_line(text, entry.start) };
        }

        entry := docs[next_docs];

        next_docs += 1;

        if entry.header || !is_doc_format_key(entry.path) {
            return .{ kind = .CONFIG, message = unknown_setting_message(tprint("doc.format.%", entry.path)), line = config_line(text, entry.start) };
        }

        raw := slice(text, entry.value, entry.end - entry.value);
        failure := check_setting_text(entry.path, raw, config_line(text, entry.start));

        if failure.kind != .NONE return failure;

        array_add(*config.doc_format, Doc_Setting.{ copy_string(entry.path), copy_string(raw) });
    }

    // The settings move into the result; the rest of the decoded file is released.
    doc_keep := config.doc_format;
    root := config.root;

    config.* = file.format.settings;
    config.doc_format = doc_keep;
    config.root = root;
    file.format.settings = .{};

    return .{};
}

config_line :: (text: string, offset: int) -> int {
    line := 1;
    for 0..offset - 1 if text[it] == 10 line += 1;
    return line;
}

// Decodes `key = text` as a `[format]` table. The key is one of the settings, so what
// comes back is that setting alone, validated by the schema.
decode_setting :: (key: string, text: string, line: int) -> Config_Section, Format_Error {
    section, error := Toml.from_toml(Config_Section, tprint("% = %\n", key, text));

    if error.kind != .NONE return section, .{ kind = .CONFIG, message = error.message, line = line };

    return section, .{};
}

check_setting_text :: (key: string, text: string, line: int) -> Format_Error {
    section, failure := decode_setting(key, text, line);

    defer Toml.free_toml(*section);

    return failure;
}

// Sets one `[format]` setting from `key = text`, the value written as in the file. `key` is one of
// FORMAT_KEYS.
apply_setting_text :: (config: *Format_Config, key: string, text: string, line: int) -> Format_Error {
    section, failure := decode_setting(key, text, line);

    defer Toml.free_toml(*section);

    if failure.kind != .NONE return failure;

    move_setting(config, *section.settings, key);

    return .{};
}

// Copies the setting `key` from a decoded section: the member of Format_Config with that name.
// `ignore` is the one setting that owns memory; the globs it replaces are released and the
// decoded ones move over. The other members are copied by statements written from the struct
// while compiling (`setting_moves`), so a lookup is a comparison of `key` and one assignment.
move_setting :: (config: *Format_Config, from: *Format_Config, key: string) {
    if key == "ignore" {
        for config.ignore free(it);

        array_free(config.ignore);
        config.ignore = from.ignore;
        from.ignore = type_of(from.ignore).{};

        return;
    }

    #insert -> string {
        return setting_moves(Format_Config);
    };
}

// Records the `[doc.format]` setting `key` (one of DOC_FORMAT_KEYS) after checking its value.
apply_doc_key :: (config: *Format_Config, key: string, value: string, line_number: int) -> Format_Error {
    failure := check_setting_text(key, value, line_number);

    if failure.kind != .NONE return failure;

    array_add(*config.doc_format, Doc_Setting.{ copy_string(key), copy_string(value) });

    return .{};
}

is_doc_format_key :: (key: string) -> bool {
    for DOC_FORMAT_KEYS if it == key return true;
    return false;
}

doc_example_config :: (config: Format_Config) -> Format_Config {
    inner := config;
    for config.doc_format apply_setting_text(*inner, it.key, it.value, 0);
    return inner;
}

FORMAT_KEYS :: string.["indent-width", "case-indent", "case-body-indent", "max-blank-lines", "max-width", "brace-style", "blank-lines-between-items", "blank-line-after-declarations", "blank-lines-around-blocks", "blank-line-between-cases", "blank-line-before-comments", "blank-line-after-guards", "blank-line-before-return", "format-doc-examples", "ignore"];

// The settings `[doc.format]` can override: those of `[format]` that apply to code in a block.
DOC_FORMAT_KEYS :: string.["indent-width", "case-indent", "case-body-indent", "max-blank-lines", "max-width", "brace-style", "blank-lines-between-items", "blank-line-after-declarations", "blank-lines-around-blocks", "blank-line-between-cases", "blank-line-before-comments", "blank-line-after-guards", "blank-line-before-return"];

// The error for an unknown `[format]` or `[doc.format]` setting `key`: it names the nearest known
// key when there is one within a third of its length.
unknown_setting_message :: (key: string) -> string {
    prefix := "format.";
    keys: [] string = FORMAT_KEYS;
    name := key;

    if begins_with(key, "doc.format.") {
        prefix = "doc.format.";
        keys = DOC_FORMAT_KEYS;
        name = slice(key, prefix.count, key.count - prefix.count);
    } else if begins_with(key, "format.") {
        name = slice(key, prefix.count, key.count - prefix.count);
    }

    path := tprint("%%", prefix, name);

    note := tprint("unknown setting `%`", path);

    limit := max(1, name.count / 3);
    best := -1;
    best_distance := limit + 1;

    for keys {
        distance := edit_distance(name, it);

        if distance < best_distance {
            best = it_index;
            best_distance = distance;
        }
    }

    if best >= 0 return tprint("%; did you mean `%%`?", note, prefix, keys[best]);

    return note;
}

// Is `path` (absolute) ignored by `config`? Globs are relative to the config's directory:
// `*` matches within one path component, `**` across components, `?` one character.
// A glob that matches a directory also ignores everything under it.
config_ignores :: (config: Format_Config, path: string) -> bool {
    if !config.ignore.count || !config.root.count return false;

    root := config.root;
    if !begins_with(path, root) return false;

    relative := slice(path, root.count, path.count - root.count);
    while relative.count && relative[0] == #char "/" relative = slice(relative, 1, relative.count - 1);

    for glob: config.ignore {
        if glob_path_match(glob, relative) return true;
    }

    return false;
}

// `glob` against a relative path: a trailing `/` on the pattern is dropped, an empty pattern
// matches nothing, and a pattern that matches a directory prefix (`tests/corpus` for
// `tests/corpus/a.jai`) matches the path too.
glob_path_match :: (glob: string, relative: string) -> bool {
    pattern := glob;
    while pattern.count && pattern[pattern.count - 1] == #char "/" pattern.count -= 1;

    if !pattern.count return false;
    if match_glob(pattern, relative) return true;

    for *relative {
        if it.* == #char "/" && match_glob(pattern, slice(relative, 0, it_index)) return true;
    }

    return false;
}

match_glob :: (pattern: string, text: string) -> bool {
    if !pattern.count return !text.count;

    if begins_with(pattern, "**") {
        rest := slice(pattern, 2, pattern.count - 2);
        if rest.count && rest[0] == #char "/" {
            // `**/x` also matches `x` at the top.
            if match_glob(slice(rest, 1, rest.count - 1), text) return true;
        }

        for i: 0..text.count {
            if match_glob(rest, slice(text, i, text.count - i)) return true;
        }

        return false;
    }

    c := pattern[0];
    if c == #char "*" {
        rest := slice(pattern, 1, pattern.count - 1);

        for i: 0..text.count {
            if match_glob(rest, slice(text, i, text.count - i)) return true;
            if i < text.count && text[i] == #char "/" break;
        }

        return false;
    }

    if !text.count return false;

    if c == #char "?" {
        if text[0] == #char "/" return false;
    } else if c != text[0] {
        return false;
    }

    return match_glob(slice(pattern, 1, pattern.count - 1), slice(text, 1, text.count - 1));
}

#scope_file

// The source of `move_setting` for the plain settings of `T`, written while compiling: one
// `if key == "name" { config.name = from.name; return; }` per member. A member that a file
// cannot set (`@Toml(skip)`) and the lists, which own memory, are left out. Add a setting to
// Format_Config and it is moved with no change here; a setting that owns memory needs its own
// case in `move_setting`.
setting_moves :: (T: Type) -> string {
    info := cast(*Type_Info_Struct) type_info(T);
    builder: String_Builder;
    builder.allocator = temp;

    for member: info.members {
        if member.type.type == .ARRAY continue;

        skipped := false;

        for member.notes {
            note, _ := Reflect.parse_note(it,, temp);

            if !Reflect.same_name(note.name, "Toml") continue;

            for note.arguments if it.form == .VALUE && Reflect.same_name(it.value, "skip") skipped = true;
        }

        if skipped continue;

        print_to_builder(*builder, "if key == \"%\" { config.% = from.%; return; }\n", kebab_case(member.name), member.name, member.name);
    }

    return builder_to_string(*builder,, temp);
}

// `name` with each `_` written `-`: a member's key in the file.
kebab_case :: (name: string) -> string {
    key := copy_string(name,, temp);

    for *key if it.* == #char "_" it.* = #char "-";

    return key;
}

// Insertions, deletions and substitutions turning `a` into `b`; names past 63 bytes count as far.
edit_distance :: (a: string, b: string) -> int {
    if a.count > 63 || b.count > 63 return 1000;

    previous: [64] int;
    current: [64] int;

    for 0..b.count previous[it] = it;

    for i: 1..a.count {
        current[0] = i;

        for j: 1..b.count {
            cost := 1;
            if a[i - 1] == b[j - 1] cost = 0;

            current[j] = min(previous[j] + 1, min(current[j - 1] + 1, previous[j - 1] + cost));
        }

        memcpy(previous.data, current.data, (b.count + 1) * size_of(s64));
    }

    return previous[b.count];
}

#scope_module

// The settings that apply in `directories[0]`: those of the jacket.toml there, then the shared ones of its workspace, then
// those of the files above it, nearest first; the first to set a key wins. `texts` are the files of `directories`, the
// nearest first, and the nearest is known to be valid. On an error `file` is the index of the file that holds it.
inherited_config :: (directories: [] string, texts: [] string, read: Format_File_Reader) -> config: Format_Config, file: int, Format_Error {
    documents := NewArray(texts.count, Toml.Toml_Document);

    defer {
        for *documents Toml.free_toml(it);
        array_free(documents);
    }

    // A file above that is not TOML gives nothing; the tools that run in its own folder report it.
    for texts {
        document, error := Toml.parse_toml(it);

        if error.kind == .NONE documents[it_index] = document;
    }

    settings: [..] Inherited_Setting;

    defer array_free(settings);

    collect_settings(*settings, documents, texts, 0, .["format"], .["doc", "format"]);
    workspace := workspace_index(directories, documents, read);

    if workspace >= 0 collect_settings(*settings, documents, texts, workspace, .["workspace", "format"], .["workspace", "doc", "format"]);

    for 1..texts.count - 1 collect_settings(*settings, documents, texts, it, .["format"], .["doc", "format"], paths = false);

    config: Format_Config;

    for settings {
        failure: Format_Error;

        if it.doc {
            if !is_doc_format_key(it.key) return config, it.file, .{ kind = .CONFIG, message = unknown_setting_message(tprint("doc.format.%", it.key)), line = it.line };

            failure = apply_doc_key(*config, it.key, it.value, it.line);
        } else {
            if !is_format_key(it.key) return config, it.file, .{ kind = .CONFIG, message = unknown_setting_message(tprint("format.%", it.key)), line = it.line };

            failure = apply_setting_text(*config, it.key, it.value, it.line);
        }

        if failure.kind != .NONE return config, it.file, failure;
    }

    return config, 0, .{};
}

is_format_key :: (key: string) -> bool {
    for FORMAT_KEYS if it == key return true;
    return false;
}

#scope_file

// A key of `[format]`, or of `[doc.format]` when `doc` is set, and the file and line it was written in.
Inherited_Setting :: struct {
    doc: bool;
    key: string;
    value: string; // as written; in temporary storage
    file: int;
    line: int;
}

// Adds the keys of the tables `format` and `doc_format` of file `file` that no earlier file set. `ignore` holds globs
// relative to the folder of its own file, so it is left out unless `paths`.
collect_settings :: (settings: *[..] Inherited_Setting, documents: [] Toml.Toml_Document, texts: [] string, file: int, format: [] string, doc_format: [] string, paths := true) {
    for table: ([] string).[format, doc_format] {
        node, _ := Toml.get(documents[file].root, table);

        if !node || node.kind != .TABLE continue;

        doc := it_index == 1;

        for member: node.members {
            if member.key == "ignore" && !paths continue;

            set := false;

            for settings.* if it.doc == doc && it.key == member.key set = true;

            if set continue;

            span := member.value.span;
            setting := array_add(settings);

            setting.doc = doc;
            setting.key = copy_string(member.key,, temp);
            // A table written as a header has no text of its own; as an empty one it is refused with the setting's message.
            setting.value = ifx member.value.kind == .TABLE then "{}" else copy_string(slice(texts[file], span.start, span.end - span.start),, temp);
            setting.file = file;
            setting.line = config_line(texts[file], member.key_span.start);
        }
    }
}

// Which of `directories` is the root of the workspace that `directories[0]` belongs to, or -1: itself when it lists
// members, else the nearest one above that lists it. The rules are those of `jacket`.
workspace_index :: (directories: [] string, documents: [] Toml.Toml_Document, read: Format_File_Reader) -> int {
    for document, level: documents {
        list, _ := Toml.get(document.root, .["workspace", "members"]);

        if !list || list.kind != .ARRAY || !list.items.count continue;
        if level == 0 return 0;

        above := ifx directories[level] == "/" then 1 else directories[level].count + 1;
        folder := slice(directories[0], above, directories[0].count - above);

        for pattern: list.items {
            if pattern.kind != .STRING || !names_folder(pattern.text, folder) continue;

            // A `*` also matches the dependencies cloned beside the members.
            if contains(pattern.text, "*") && is_checkout(directories[0], read) continue;

            return level;
        }
    }

    return -1;
}

// Whether the member pattern `pattern` is the relative path `folder`; `*` stays within one part of a path.
names_folder :: (pattern: string, folder: string) -> bool {
    parts := split(folder, "/",, temp);
    matched := 0;

    for split(trim_right(pattern, "/"), "/",, temp) {
        if it == "." continue;
        if matched >= parts.count || !match_glob(it, parts[matched]) return false;

        matched += 1;
    }

    return matched == parts.count;
}

// Whether `directory` is a git checkout of its own: a submodule has a `.git` file, a clone a `.git` folder.
is_checkout :: (directory: string, read: Format_File_Reader) -> bool {
    _, submodule := read(tprint("%/.git", directory));
    if submodule return true;

    _, clone := read(tprint("%/.git/HEAD", directory));

    return clone;
}
