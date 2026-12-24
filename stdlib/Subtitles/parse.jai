#scope_module
// Frees the sections and tables, and the text itself when `load_subtitles_from_file` read it.
release_subtitles :: (subtitles: *Subtitles) {
    H.deinit(*subtitles.sections_by_name);

    for *section: subtitles.all_sections {
        for *instant: section.instants array_free(instant.lines);
        array_free(section.instants);
        array_free(section.events);
    }

    array_free(subtitles.all_sections);
    if subtitles.data_owned && subtitles.data.data != null Basic.free(subtitles.data);

    subtitles.* = .{};
}

#scope_export
// Reads and parses a subtitle file. Returns false when it cannot be read or is malformed; the
// problem is reported through the log. Its sections, tables and `data` belong to the caller.
//
// To free a script, load it with a pool and release the pool:
//
// ```jai,skip_on(wasm)
// P :: #import "Pool";
// F :: #import "Extensions/File";
//
// folder := F.make_temp_dir("jai-doc-subtitles-");
// defer F.remove_temp_dir(*folder);
// path := F.join(folder.path, "intro.txt");
// assert(!F.failed(F.write_text(path, "[1]\n: intro\n= ALICE 1.25\nHello\n")));
//
// pool: P.Pool;
// P.set_allocators(*pool);
// defer P.release(*pool);
//
// ok, script := load_subtitles_from_file(path,, allocator = .{ P.pool_allocator_proc, *pool });
// assert(ok && script.all_sections.count == 1);
// ```
// Sources: [@jblow-stream-2024-10-06-vr-christian-stream, 0:09:07]
load_subtitles_from_file :: (path: string) -> bool, Subtitles {
    bytes, read_ok := F.read_entire_file(path);
    if !read_ok return false, .{};

    ok, subtitles := parse_subtitles(bytes, path);
    if !ok {
        Basic.free(bytes);
        return false, .{};
    }

    subtitles.data_owned = true;

    return true, subtitles;
}

#scope_module
// Parses subtitle text, which opens with a `[1]` version line. `:name` starts a section (`::name` marks it finalized), `=speaker 1.5`
// starts a timed instant, the lines after it are speech, `++ text` is a stage direction, and
// `+name parameter begin end` adds an event. The sections point into `data`, which must outlive
// them. `short_name` names the source in error messages.
parse_subtitles :: (data: string, short_name: string) -> bool, Subtitles {
    handler: T.Text_File_Handler;

    T.start_from_memory(*handler, short_name, short_name, data);
    defer T.deinit(*handler);
    subtitles := Subtitles.{ data = data };

    if handler.failed return false, .{};

    // The names seen so far; `sections_by_name` is filled once the sections have stopped moving.
    names: H.Table(string, bool);

    defer H.deinit(*names);

    section_index: s64 = -1;
    instant_index: s64 = -1;

    while true {
        line, found := T.consume_next_line(*handler);
        if !found break;

        if line[0] == #char ":" {
            finalized := line.count > 1 && line[1] == #char ":";
            prefix: s64 = 1;

            if finalized prefix = 2;

            name, rest := T.break_by_spaces(.{ line.count - prefix, line.data + prefix });
            embed, extra := T.break_by_spaces(rest);

            if name.count == 0 || extra.count != 0 return parse_failed(*subtitles, handler, "invalid section declaration");
            if H.table_find_pointer(*names, name) return parse_failed(*subtitles, handler, "duplicate section name");

            H.table_add(*names, name, true);

            section := Records.Scene.{ name = name, embed = embed };
            if finalized section.flags = .FINALIZED;

            array_add(*subtitles.all_sections, section);
            section_index = subtitles.all_sections.count - 1;
            instant_index = -1;
            continue;
        }

        if section_index < 0 return parse_failed(*subtitles, handler, "content requires a section");

        section := *subtitles.all_sections[section_index];

        if line[0] == #char "=" {
            speaker, rest := T.break_by_spaces(.{ line.count - 1, line.data + 1 });
            time_token, extra := T.break_by_spaces(rest);

            if speaker.count == 0 || extra.count != 0 return parse_failed(*subtitles, handler, "invalid instant");

            instant := Records.Utterance.{ speaker = speaker };
            if speaker == "_" instant.speaker = "";

            if time_token.count > 0 {
                value, valid := parse_time(time_token);
                if !valid return parse_failed(*subtitles, handler, "invalid instant time");
                instant.time = value;
            }

            if section.instants.count >= 0x7fffffff return parse_failed(*subtitles, handler, "too many instants");

            array_add(*section.instants, instant);
            instant_index = section.instants.count - 1;
        } else if line[0] == #char "+" && (line.count < 2 || line[1] != #char "+") {
            name, rest := T.break_by_spaces(.{ line.count - 1, line.data + 1 });
            parameter, after_parameter := T.break_by_spaces(rest);
            begin_token, after_begin := T.break_by_spaces(after_parameter);
            end_token, extra := T.break_by_spaces(after_begin);

            if name.count == 0 || extra.count > 0 return parse_failed(*subtitles, handler, "invalid event");

            event := Records.Cue.{ name = name, parameter = parameter, instant_index = cast(s32) instant_index };

            if begin_token.count > 0 {
                value, valid := parse_time(begin_token);
                if !valid return parse_failed(*subtitles, handler, "invalid event begin time");
                event.time_begin = value;
            } else {
                if instant_index < 0 return parse_failed(*subtitles, handler, "untimed event requires an instant");
                event.time_begin = section.instants[instant_index].time;
            }

            if end_token.count > 0 {
                value, valid := parse_time(end_token);
                if !valid return parse_failed(*subtitles, handler, "invalid event end time");
                event.time_end = value;
            }

            array_add(*section.events, event);
        } else {
            if instant_index < 0 return parse_failed(*subtitles, handler, "line requires an instant");

            spoken := Records.Dialogue_Line.{ type = .SPOKEN, text = line };

            if line.count >= 2 && line[0] == #char "+" && line[1] == #char "+" {
                spoken.type = .DIRECTION;
                spoken.text = Strings.trim(.{ line.count - 2, line.data + 2 });
            }

            array_add(*section.instants[instant_index].lines, spoken);
        }
    }

    for *section: subtitles.all_sections H.table_add(*subtitles.sections_by_name, section.name, section);

    return true, subtitles;
}

#scope_file
Basic :: #import "Basic";

parse_time :: (token: string) -> float64, bool {
    value, valid, rest := string_to_float64(token);
    return value, valid && rest.count == 0;
}

parse_failed :: (subtitles: *Subtitles, handler: T.Text_File_Handler, message: string) -> bool, Subtitles {
    T.error(handler, "%", message);
    release_subtitles(subtitles);
    return false, .{};
}
