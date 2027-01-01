use super::*;

#[test]
fn lines_of_lf_text() {
    let text = "ab\ncd\n";
    let index = LineIndex::new(text);

    assert_eq!(index.line_count(), 3);
    assert_eq!(index.line_range(0), Some((0, 2)));
    assert_eq!(index.line_range(1), Some((3, 5)));
    assert_eq!(index.line_range(2), Some((6, 6)));
    assert_eq!(index.line_range(3), None);
    assert_eq!(index.line_start(4), 3);
    assert_eq!(index.line_end(3), 5);
}

#[test]
fn crlf_line_ends_exclude_the_carriage_return() {
    let text = "ab\r\ncd\r\n\r\nef\r";
    let index = LineIndex::new(text);
    let lines: Vec<&str> = index.lines().map(|(a, b)| &text[a..b]).collect();

    assert_eq!(lines, ["ab", "cd", "", "ef", ""]);
    // On the `\r` itself the position is the line's end, not past it.
    assert_eq!(index.utf16_position(text, 2), Some((0, 2)));
    assert_eq!(index.utf16_position(text, 3), Some((0, 2)));
    assert_eq!(index.line_start(5), 4);
    assert_eq!(index.line_end(5), 6);
}

#[test]
fn empty_text_has_one_empty_line() {
    let index = LineIndex::new("");

    assert_eq!(index.line_count(), 1);
    assert_eq!(index.line_range(0), Some((0, 0)));
    assert_eq!(index.line_col("", 0), (1, 1));
    assert_eq!(index.utf16_position("", 0), Some((0, 0)));
    assert_eq!(index.offset_utf16("", 0, 5), 0);
    assert_eq!(index.offset_utf16("", 3, 0), 0);
}

#[test]
fn offsets_at_and_past_the_end() {
    let text = "ab\ncd";
    let index = LineIndex::new(text);

    assert_eq!(index.line_col(text, 5), (2, 3));
    assert_eq!(index.line_col(text, 99), (2, 3));
    assert_eq!(index.utf16_position(text, 5), Some((1, 2)));
    assert_eq!(index.utf16_position(text, 6), None);
    assert_eq!(index.line_end(99), 5);
    let ends_in_newline = "ab\n";
    let index = LineIndex::new(ends_in_newline);

    assert_eq!(index.line_col(ends_in_newline, 3), (2, 1));
    assert_eq!(index.utf16_position(ends_in_newline, 3), Some((1, 0)));
    assert_eq!(index.offset_utf16(ends_in_newline, 1, 0), 3);
    // A line past the last one names the end of the text.
    assert_eq!(index.offset_utf16(ends_in_newline, 2, 0), 3);
    assert_eq!(index.offset_utf16(ends_in_newline, u32::MAX, u32::MAX), 3);
}

#[test]
fn columns_in_characters_bytes_and_utf16() {
    // 'é' is 2 bytes and 1 unit; the emoji is 4 bytes and 2 units.
    let text = "x\né😀z";
    let index = LineIndex::new(text);
    let z = text.find('z').unwrap();

    assert_eq!(index.line_col(text, z), (2, 3));
    assert_eq!(index.line_byte_col(z), (2, 7));
    assert_eq!(index.utf16_position(text, z), Some((1, 3)));
    assert_eq!(index.offset_utf16(text, 1, 3), z);
    // The middle of the emoji, in bytes and in UTF-16 units.
    assert_eq!(index.utf16_position(text, z - 2), None);
    // A column between the halves of a pair names the start of the character.
    assert_eq!(index.offset_utf16(text, 1, 2), z - 4);
    assert_eq!(index.offset_utf16(text, 1, 1), z - 4);
    assert_eq!(index.offset_utf16(text, 1, 0), 2);
    // Offsets inside a character are moved back for the character column.
    assert_eq!(index.line_col(text, z - 2), (2, 2));
    // Past the line's end names the end.
    assert_eq!(index.offset_utf16(text, 1, 40), text.len());
}

#[test]
fn line_start_of_free_function() {
    let text = "a\nbc\r\nd";

    assert_eq!(line_start(text, 0), 0);
    assert_eq!(line_start(text, 3), 2);
    assert_eq!(line_start(text, 7), 6);
    assert_eq!(line_start(text, 100), 6);
    assert_eq!(line_start("é", 1), 0);
}

#[test]
fn source_file_columns_count_bytes() {
    let file = SourceFile::new("a.jai".into(), "é\nxy\r\nz".into());

    assert_eq!(file.line_col(2), (1, 3));
    assert_eq!(file.line_col(3), (2, 1));
    assert_eq!(file.line_text(2), "xy");
    assert_eq!(file.line_text(3), "z");
    assert_eq!(file.offset_of(2, 2), 4);
    assert_eq!(file.offset_of(9, 9), file.text.len() as u32);
}

/// A short text made of the characters that matter: both line endings, a 2-byte character
/// and an astral one.
fn random_text(seed: &mut u64) -> String {
    let mut next = || {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (*seed >> 33) as usize
    };
    let alphabet = ['a', 'b', ' ', '\n', '\r', '\n', 'é', '😀', '\u{2028}'];
    let len = next() % 30;

    (0..len)
        .map(|_| alphabet[next() % alphabet.len()])
        .collect()
}

/// A line table written the plain way, the reference the shared one must agree with: `\r\n`,
/// `\n` and a lone `\r` each end a line.
fn reference(text: &str) -> (Vec<usize>, Vec<usize>) {
    let bytes = text.as_bytes();
    let mut starts = vec![0];
    let mut ends = vec![];
    let mut at = 0;

    while at < bytes.len() {
        match bytes[at] {
            b'\r' if bytes.get(at + 1) == Some(&b'\n') => {
                ends.push(at);
                starts.push(at + 2);
                at += 2;
            }
            b'\r' | b'\n' => {
                ends.push(at);
                starts.push(at + 1);
                at += 1;
            }
            _ => at += 1,
        }
    }

    ends.push(text.len());
    (starts, ends)
}

#[test]
fn utf16_positions_agree_with_the_original_on_random_text() {
    let mut seed = 7;

    for _ in 0..2000 {
        let text = random_text(&mut seed);
        let index = LineIndex::new(&text);
        let (starts, ends) = reference(&text);

        for byte in 0..=text.len() {
            if !text.is_char_boundary(byte) {
                assert_eq!(index.utf16_position(&text, byte), None);
                continue;
            }

            let line = starts.partition_point(|s| *s <= byte) - 1;
            let end = ends[line];
            let want = (
                line as u32,
                text[starts[line]..byte.min(end)].encode_utf16().count() as u32,
            );

            assert_eq!(
                index.utf16_position(&text, byte),
                Some(want),
                "{text:?} at {byte}"
            );

            // And back, unless the offset sat inside a line ending.
            if byte <= end {
                assert_eq!(
                    index.offset_utf16(&text, want.0, want.1),
                    byte,
                    "{text:?} at {byte}"
                );
            }
        }
    }
}

#[test]
fn char_columns_agree_with_counting_from_the_line_start() {
    let mut seed = 99;

    for _ in 0..2000 {
        let text = random_text(&mut seed);
        let index = LineIndex::new(&text);

        for byte in 0..=text.len() + 2 {
            let clamped = text.floor_char_boundary(byte.min(text.len()));
            let (starts, _) = reference(&text);
            let line = starts.partition_point(|s| *s <= clamped);
            let start = starts[line - 1];
            let col = text[start..clamped].chars().count() + 1;

            assert_eq!(
                index.line_col(&text, byte),
                (line, col),
                "{text:?} at {byte}"
            );
            assert_eq!(line_start(&text, clamped), start);
            assert_eq!(index.line_start(clamped), start);
            assert_eq!(
                line_end(&text, clamped),
                index.line_end(clamped),
                "{text:?} at {clamped}"
            );
        }
    }
}

#[test]
fn naming_the_typechecked_message_is_tracked_per_build() {
    let named = |usage: &TypecheckedUse| usage.get() & TYPECHECKED_NAMED != 0;
    let (first, second) = (TypecheckedUse::default(), TypecheckedUse::default());
    let mut a = SourceMap::default();
    let mut b = SourceMap::default();

    a.share_typechecked_use(first.clone());
    b.share_typechecked_use(second.clone());
    b.set_library_root(["/lib".into()]);
    a.add("/app/main.jai", "m: *Message_Typechecked;".into());
    assert!(named(&first));
    assert!(!named(&second));
    b.add("/app/other.jai", "x :: 1;".into());
    assert!(!named(&second));
    // The record definition and its delivery code do not count.
    b.add(
        "/lib/Compiler/contract-records.jai",
        "Message_Typechecked :: struct {}".into(),
    );
    assert!(!named(&second));
    // A map that named it before joining a build brings that along.
    let mut c = SourceMap::default();

    c.add("/app/late.jai", "Message_Typechecked".into());
    c.share_typechecked_use(second.clone());
    assert!(named(&second));
}

/// Whether a map that was given one file `text` at `path` reports each flag.
fn flags_of(path: &str, text: &str) -> (bool, bool, bool) {
    let mut map = SourceMap::default();

    map.set_library_root(["/lib/".into(), "C:\\lib".into()]);
    map.add(path, text.into());

    let usage = map.typechecked_use.get();

    (
        usage & TYPECHECKED_NAMED != 0,
        usage & CODE_NODES_NAMED != 0,
        map.may_export_typed_code(),
    )
}

#[test]
fn a_name_counts_wherever_the_text_spells_it() {
    let message = |text: &str| flags_of("/app/a.jai", text);

    assert_eq!(message("m: *Message_Typechecked;"), (true, false, false));
    assert_eq!(message("x := compiler_get_nodes(c);"), (false, true, true));
    assert_eq!(message("x :: 1;"), (false, false, false));
    // Comments, strings, `#insert` text and dead branches all count: the text is not lexed.
    assert!(message("// Message_Typechecked\nx :: 1;").0);
    assert!(message("/* compiler_get_nodes */ x :: 1;").1);
    assert!(message("s :: \"Message_Typechecked\";").0);
    assert!(message("#insert \"c := compiler_get_nodes(w);\";").1);
    assert!(message("#if false { m: *Message_Typechecked; }").0);
    // Part of a longer name counts, a partial spelling does not.
    assert!(message("My_Message_Typechecked_2 :: 1;").0);
    assert!(message("x_compiler_get_nodes_y :: 1;").1);
    assert_eq!(
        message("Message_Typecheck compiler_get_node"),
        (false, false, false)
    );
    assert_eq!(
        message("message_typechecked Compiler_get_nodes"),
        (false, false, false)
    );
    assert_eq!(
        message("Message_ Typechecked compiler_get nodes"),
        (false, false, false)
    );
    // Both at once.
    assert_eq!(
        message("Message_Typechecked; compiler_get_nodes;"),
        (true, true, true)
    );
}

#[test]
fn a_name_is_found_at_every_position_and_beside_every_byte() {
    for name in ["Message_Typechecked", "compiler_get_nodes"] {
        // More than a window of bytes before the name, and after it the end of the text, one
        // byte and more than a step of the window.
        for before in 0..=WINDOW + 1 {
            for after in [0, 1, WINDOW] {
                for filler in ["_", "é", " "] {
                    let text = format!("{}{name}{}", filler.repeat(before), filler.repeat(after));
                    let wanted = if name == "Message_Typechecked" {
                        TYPECHECKED_NAMED
                    } else {
                        CODE_NODES_NAMED
                    };

                    assert_eq!(
                        names_in(&text, TYPECHECKED_NAMED | CODE_NODES_NAMED),
                        wanted,
                        "{text:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_files_that_define_the_names_do_not_count() {
    // The record's definition and the `Compiler` module's declaration of `compiler_get_nodes`.
    assert_eq!(
        flags_of(
            "/lib/Compiler/contract-records.jai",
            "Message_Typechecked :: struct {}"
        ),
        (false, false, false)
    );
    assert_eq!(
        flags_of("/lib/Compiler/workspace.jai", "compiler_get_nodes :: ();"),
        (false, false, false)
    );
    // Each exclusion is for its own name only.
    assert_eq!(
        flags_of(
            "/lib/Compiler/workspace.jai",
            "Message_Typechecked compiler_get_nodes"
        ),
        (true, false, false)
    );
    assert_eq!(
        flags_of("/lib/Compiler/contract-records.jai", "compiler_get_nodes"),
        (false, true, true)
    );
    assert_eq!(
        flags_of("C:\\lib\\Compiler\\workspace.jai", "compiler_get_nodes"),
        (false, false, false)
    );
    // Only the library's own files are left out, not a program's that are named like them.
    assert_eq!(
        flags_of("/app/modules/Compiler/workspace.jai", "compiler_get_nodes"),
        (false, true, true)
    );
    assert_eq!(
        flags_of("/library/Compiler/workspace.jai", "compiler_get_nodes"),
        (false, true, true)
    );
    assert_eq!(
        flags_of(
            "/app/Compiler/contract-records.jai",
            "Message_Typechecked :: struct {}"
        ),
        (true, false, false)
    );
}

#[test]
fn the_flags_turn_on_as_files_are_added_and_stay_on() {
    let mut map = SourceMap::default();

    map.add("/app/a.jai", "x :: 1;".into());
    assert!(!map.may_export_typed_code());
    map.add("/app/b.jai", "y := compiler_get_nodes;".into());
    assert!(map.may_export_typed_code());
    assert_eq!(map.typechecked_use.get(), CODE_NODES_NAMED);
    map.add("/app/c.jai", "z: Message_Typechecked;".into());
    assert_eq!(
        map.typechecked_use.get(),
        CODE_NODES_NAMED | TYPECHECKED_NAMED
    );
    map.add("/app/d.jai", "w :: 1;".into());
    assert_eq!(
        map.typechecked_use.get(),
        CODE_NODES_NAMED | TYPECHECKED_NAMED
    );
    // A file added whole counts as one added from text; replacing text does not look again.
    let mut other = SourceMap::default();

    other.add_file(SourceFile::new(
        "/app/e.jai".into(),
        "compiler_get_nodes".into(),
    ));
    assert!(other.may_export_typed_code());

    let mut replaced = SourceMap::default();
    let id = replaced.add("/app/f.jai", "x :: 1;".into());

    replaced.replace_text(id, "Message_Typechecked".into());
    assert!(!replaced.may_export_typed_code());
    assert_eq!(replaced.typechecked_use.get(), 0);
}

#[test]
fn the_names_are_found_the_way_a_substring_search_finds_them() {
    let mut seed = 7u64;
    let pieces = [
        "Message_Typechecked",
        "compiler_get_nodes",
        "Message_",
        "Typechecked",
        "compiler_get_",
        "_get_nodes",
        "_",
        "__",
        "_T",
        "_g",
        "e_T",
        "r_g",
        "é",
        " x ",
        "\n",
    ];

    // Miri interprets each search: fewer texts, from the same pieces.
    let texts = if cfg!(miri) {
        800
    } else {
        4000
    };

    for _ in 0..texts {
        let mut text = String::new();

        for _ in 0..=(seed % 7) {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            text.push_str(pieces[(seed >> 33) as usize % pieces.len()]);
        }

        let found = names_in(&text, TYPECHECKED_NAMED | CODE_NODES_NAMED);

        for (bit, name) in [
            (TYPECHECKED_NAMED, "Message_Typechecked"),
            (CODE_NODES_NAMED, "compiler_get_nodes"),
        ] {
            assert_eq!(found & bit != 0, text.contains(name), "{text:?}");
        }
    }
}

#[test]
fn updating_after_random_edits_matches_a_full_rebuild() {
    let mut seed = 31;

    for _ in 0..300 {
        let mut text = random_text(&mut seed);
        let mut index = LineIndex::new(&text);

        for _ in 0..20 {
            let piece = random_text(&mut seed);
            let at = |seed: &mut u64| {
                *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                text.floor_char_boundary((*seed >> 33) as usize % (text.len() + 1))
            };
            let start = at(&mut seed);
            let end = at(&mut seed).max(start);

            text.replace_range(start..end, &piece);
            index.update(&text, start);
            assert_eq!(
                index,
                LineIndex::new(&text),
                "{text:?} after an edit at {start}"
            );
        }
    }
}

#[test]
fn a_lone_carriage_return_ends_a_line() {
    let text = "ab\rcd\r\nef\ngh";
    let index = LineIndex::new(text);
    let lines: Vec<&str> = index.lines().map(|(a, b)| &text[a..b]).collect();

    assert_eq!(lines, ["ab", "cd", "ef", "gh"]);
    assert_eq!(index.offset_utf16(text, 1, 1), 4);
    assert_eq!(index.utf16_position(text, 6), Some((1, 2)));
    assert_eq!(line_start(text, 4), 3);
    assert_eq!(line_end(text, 3), 5);
}

#[test]
fn typing_a_newline_after_a_carriage_return_updates_the_index() {
    let before = "ab\rcd";
    let after = "ab\r\ncd";
    let mut index = LineIndex::new(before);

    index.update(after, 3);
    assert_eq!(index, LineIndex::new(after));
}

#[test]
fn a_workspace_is_not_read_by_its_own_sources() {
    let usage = TypecheckedUse::default();
    let mut host = SourceMap::default();
    let mut workspace = SourceMap::default();
    let outside = |map: &SourceMap| map.typechecked_use_outside();

    host.share_typechecked_use(usage.clone());
    workspace.share_typechecked_use(usage);
    // A library the program imports (`Program_Print`) names the message and reads bodies, but no
    // code of the workspace itself can receive the workspace's messages.
    workspace.add(
        "/lib/Program_Print/module.jai",
        "m: *Message_Typechecked; for m.procedure_bodies {}".into(),
    );
    assert_eq!(outside(&workspace), 0);
    // The metaprogram that intercepts it can, and what it reads decides what is exported.
    assert_ne!(outside(&host), 0);
    host.add(
        "/app/build.jai",
        "m: *Message_Typechecked; m.declarations;".into(),
    );
    assert_eq!(outside(&workspace), TYPECHECKED_NAMED);
}

#[test]
fn a_workspace_keeps_typed_code_only_for_sources_that_can_read_it() {
    let usage = TypecheckedUse::default();
    let mut host = SourceMap::default();
    let mut workspace = SourceMap::default();

    host.share_typechecked_use(usage.clone());
    workspace.share_typechecked_use(usage);
    // Its own library naming the message reads nothing of it, so the workspace's expressions keep no types.
    workspace.add(
        "/lib/Program_Print/module.jai",
        "m: *Message_Typechecked;".into(),
    );
    assert!(!workspace.may_export_typed_code());
    // The metaprogram that intercepts it names the message: its code can read them.
    host.add("/app/build.jai", "m: *Message_Typechecked;".into());
    assert!(workspace.may_export_typed_code());
    // Code trees carry types wherever a source asks for them, even in the workspace's own files.
    let mut alone = SourceMap::default();

    alone.add("/app/nodes.jai", "x := compiler_get_nodes(c);".into());
    assert!(alone.may_export_typed_code());
}

#[test]
fn line_breaks_are_found_in_every_position() {
    use super::find_line_break;

    for len in 0..40usize {
        for at in 0..len {
            for brk in *b"\n\r" {
                let mut bytes = vec![b'x'; len];

                bytes[at] = brk;
                assert_eq!(find_line_break(&bytes), Some(at), "{len} {at}");
            }
        }

        assert_eq!(find_line_break(&vec![b'x'; len]), None);
    }

    assert_eq!(find_line_break(b"ab\xff\x0a\x0d"), Some(3));
}

#[test]
fn a_segment_is_placed_by_the_lines_it_replaced() {
    let mut map = SourceMap::default();
    let file = map.add("a.jai", "one\ntwo {\n  x;\n}\nfive\nsix\n".into());
    // Lines 2..=4 become five lines; the text is padded to the column the block had.
    let segment = map.add_segment(
        SourceFile::segment(
            "a.jai".into(),
            "    {\n  x;\n  y;\n  z;\n}".into(),
            file,
            (2, 4),
            4,
        ),
        5,
    );

    assert_eq!(map.real_line_col(file, 0), (1, 1));
    // The line the block started on keeps its header; the lines after the block moved by two.
    assert_eq!(map.real_line_col(file, 4), (2, 1));
    assert_eq!(map.real_line_col(file, 17), (7, 1));
    assert_eq!(map.real_line_col(segment, 4), (2, 5));
    assert_eq!(map.real_line_col(segment, 21), (6, 1));

    // Replacing the same block again takes the place of the first replacement.
    let again = map.add_segment(
        SourceFile::segment("a.jai".into(), "    {\n}".into(), file, (2, 4), 4),
        2,
    );

    assert_eq!(map.real_line_col(file, 17), (4, 1));
    assert_eq!(map.real_line_col(again, 6), (3, 1));

    // A segment that holds the whole file as it is now has the editor's lines of its own.
    let whole = map.add_segment(
        SourceFile::segment(
            "a.jai".into(),
            "one\ntwo {\n}\nfive\nsix\n".into(),
            file,
            (2, 4),
            8,
        ),
        2,
    );

    assert_eq!(map.real_line_col(whole, 10), (3, 1));
}

/// The file table hands out references that outlive later additions and replacements, and a
/// clone is a snapshot. Small enough to run under Miri.
#[test]
fn file_table_references_survive_additions_and_replacements() {
    let mut map = SourceMap::default();
    let a = map.add("a.jai", Arc::from("first"));
    let shared = map.share();
    let before: &SourceFile = shared.get(a);

    for i in 0..20 {
        map.add(format!("{i}.jai"), Arc::from("more"));
    }

    map.replace_text(a, Arc::from("second"));
    let snapshot = map.clone();
    let b = map.add("b.jai", Arc::from("third"));

    assert_eq!(&*before.text, "first");
    assert_eq!(&*map.get(a).text, "second");
    assert_eq!(&*shared.get(b).text, "third");
    assert!(snapshot.try_get(b).is_none());
}

/// A replaced file is dropped as soon as no other map reads the table, and kept while one does.
#[test]
fn a_replaced_file_is_dropped_once_no_other_map_reads_it() {
    let mut map = SourceMap::default();
    let first: Arc<str> = Arc::from("first");
    let a = map.add("a.jai", first.clone());

    map.typechecked_use_outside();
    map.replace_text(a, Arc::from("second"));
    assert_eq!(Arc::strong_count(&first), 1);

    let second = map.get(a).text.clone();
    let shared = map.share();

    map.replace_text(a, Arc::from("third"));
    assert_eq!(Arc::strong_count(&second), 2);

    drop(shared);
    map.retire_segment(a);
    assert_eq!(Arc::strong_count(&second), 1);
}

/// A file is indexed by line the first time something asks, not when it is added; the answers
/// are those of an index built at once.
#[test]
fn lines_are_indexed_on_first_use() {
    let text: Arc<str> = Arc::from("one\ntwo\r\nthree");
    let file = SourceFile::new("a.jai".into(), text.clone());

    assert!(file.lines.get().is_none());
    assert_eq!(file.line_col(5), (2, 2));
    assert_eq!(file.line_text(3), "three");
    assert!(file.lines.get().is_some());
    assert_eq!(file.lines(), &LineIndex::new(&text));
}

#[test]
fn reads_of_code_records_belong_to_the_map_that_read_them() {
    let usage = TypecheckedUse::default();
    let mut host = SourceMap::default();
    let mut workspace = SourceMap::default();

    host.share_typechecked_use(usage.clone());
    workspace.share_typechecked_use(usage);
    host.note_node_read("Code_Declaration", "name");
    assert!(
        !workspace
            .node_reads_outside()
            .wants("Code_Declaration", "name"),
        "code that takes no messages reads none of their nodes"
    );
    host.note_messages_taken();
    workspace.note_messages_taken();
    workspace.note_node_read("Code_Declaration", "expression");
    workspace.note_node_read("Code_Struct", "*");

    let seen = workspace.node_reads_outside();

    assert!(seen.wants("Code_Declaration", "name"));
    assert!(
        !seen.wants("Code_Declaration", "expression"),
        "a workspace's own reads do not count"
    );
    assert!(!seen.wants("Code_Struct", "block"));

    let seen = host.node_reads_outside();

    assert!(
        seen.wants("Code_Struct", "block"),
        "a reflected type reads every member"
    );
    assert!(seen.wants("Code_Declaration", "expression"));
    assert!(!seen.wants("Code_Declaration", "name"));
}

#[test]
fn types_are_kept_once_a_reader_of_the_message_may_look_at_one() {
    let maps = || {
        let usage = TypecheckedUse::default();
        let mut host = SourceMap::default();
        let mut workspace = SourceMap::default();

        host.share_typechecked_use(usage.clone());
        workspace.share_typechecked_use(usage);
        host.add("build.jai", "m: Message_Typechecked;".into());
        host.note_node_read("Code_Declaration", "name");
        host.note_messages_taken();
        (host, workspace)
    };
    let (host, workspace) = maps();

    assert!(workspace.may_export_typed_code());
    assert!(!workspace.may_export_types());
    host.note_node_read("Code_Node", "type");
    assert!(workspace.may_export_types());
    assert!(!host.may_export_types(), "a map's own reads do not count");

    let (host, workspace) = maps();

    host.note_node_read(ALL_RECORDS, "*");
    assert!(workspace.may_export_types());
}

#[test]
fn bodies_are_exported_only_where_some_code_can_reach_one() {
    let mut map = SourceMap::default();

    map.add("/app/a.jai", "y := compiler_get_nodes(c);".into());
    // Nodes of a code value only: no name there stands for a procedure's body.
    assert!(!map.may_export_bodies());
    map.add("/app/b.jai", "z := code_of(f);".into());
    assert!(map.may_export_bodies());

    // Another workspace takes the messages of this one.
    let usage = TypecheckedUse::default();
    let mut metaprogram = SourceMap::default();
    let mut target = SourceMap::default();

    metaprogram.share_typechecked_use(usage.clone());
    target.share_typechecked_use(usage);
    metaprogram.add("/app/build.jai", "m: *Message_Typechecked;".into());
    target.add("/app/main.jai", "main :: () {}".into());
    assert!(target.may_export_bodies());
    assert!(!metaprogram.may_export_bodies());
}
