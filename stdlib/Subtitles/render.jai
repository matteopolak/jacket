// Appends a complete HTML page showing `sections` as dialogue, one block per section. Lines of
// `character_to_emphasize` are highlighted; `name_map` swaps speaker ids for display names.
format_sections_as_html :: (builder: *String_Builder, sections: [] *Subtitles_Section, character_to_emphasize := "", name_map: *H.Table(string, string) = null) {
    append(builder, HTML_HEAD);
    append(builder, "<body>\n");
    for section: sections format_section_as_html(builder, section, character_to_emphasize, name_map);
    append(builder, "\n</body>\n");
}

// Appends one section as an HTML block, without the page around it. See `format_sections_as_html`.
format_section_as_html :: (builder: *String_Builder, section: *Subtitles_Section, character_to_emphasize := "", name_map: *H.Table(string, string) = null) {
    append(builder, "<br><p></p><br>\n<div class=\"keep-together\">\n\n");
    append(builder, "<p class=\"title\">");
    append_html_text(builder, section.name);
    append(builder, "</p>\n");

    first := 0;

    while first < section.instants.count {
        speaker := section.instants[first].speaker;

        if speaker.count == 0 {
            first += 1;
            continue;
        }

        // A turn takes every instant of one speaker up to the next speaker's; instants without a
        // speaker belong to no turn and do not end one.
        next := first + 1;

        while next < section.instants.count {
            other := section.instants[next].speaker;

            if other.count > 0 && other != speaker break;
            next += 1;
        }

        append_turn_html(builder, array_view(section.instants, first, next - first), speaker == character_to_emphasize, displayed_name(speaker, name_map));
        first = next;
    }

    append(builder, "</div>");
}

// Returns `s` in double quotes with inner quotes doubled, as a CSV field. The caller frees it.
csv_quote :: (s: string) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);
    append(*builder, cast(u8) 34);

    for byte: s {
        if byte == #char "\"" append(*builder, cast(u8) 34);
        append(*builder, byte);
    }

    append(*builder, cast(u8) 34);

    return builder_to_string(*builder);
}

#scope_module

// Appends a recording script as CSV: a header row, then one row per speaker turn with its
// dialogue, directions and the wav file names to record into. `row_number` and `row_index` carry the
// numbering from row to row.
format_sections_as_csv :: (builder: *String_Builder, sections: [] *Subtitles_Section, name_map: *H.Table(string, string), row_number: *int, row_index: *int) {
    row_number.* = 0;
    append(builder, "Line #,Conversation,Character,Dialogue,Directions,Wav Filename,Conversation Filename\n");
    for section: sections format_section_as_csv(builder, section, name_map, row_number, row_index);
}

// Appends one section's CSV rows. See `format_sections_as_csv`.
format_section_as_csv :: (builder: *String_Builder, section: *Subtitles_Section, name_map: *H.Table(string, string), row_number: *int, row_index: *int) {
    row_index.* = 0;
    speaker: string;
    lines: [..] string;
    directions: [..] string;

    defer array_free(lines);
    defer array_free(directions);

    for instant: section.instants {
        if instant.speaker.count == 0 continue;

        if instant.speaker != speaker {
            if speaker.count > 0 flush_csv_lines(builder, section.name, name_map, speaker, lines, directions, row_number, row_index);
            lines.count = 0;
            directions.count = 0;
            speaker = instant.speaker;
        }

        for line: instant.lines {
            if line.type == .DIRECTION array_add(*directions, line.text);
            else if line.type == .SPOKEN array_add(*lines, line.text);
        }
    }

    if speaker.count > 0 flush_csv_lines(builder, section.name, name_map, speaker, lines, directions, row_number, row_index);
}

// Writes the CSV row for one speaker's gathered lines, if any of them has text.
flush_csv_lines :: (builder: *String_Builder, section_name: string, name_map: *H.Table(string, string), _speaker_name: string, lines: [] string, directions: [] string, row_number: *int, row_index: *int) {
    if _speaker_name.count == 0 return;

    nonempty_spoken := false;

    for line: lines if line.count > 0 {
        nonempty_spoken = true;
        break;
    }

    if !nonempty_spoken return;

    spoken := join_lines(lines);
    directed := join_lines(directions);

    defer Basic.free(spoken);
    defer Basic.free(directed);
    who := csv_quote(displayed_name(_speaker_name, name_map));
    what := csv_quote(spoken);
    how := csv_quote(directed);

    defer Basic.free(who);
    defer Basic.free(what);
    defer Basic.free(how);
    print(builder, "%,%,%,%,%,%_%.wav,%.wav\n", row_number.* + ROW_NUMBER_BASE, section_name, who, what, how, section_name, formatInt(row_index.* + 1, minimum_digits = 2), section_name);
    row_number.* += 1;
    row_index.* += 1;
}

#scope_file

ROW_NUMBER_BASE :: 262;

HTML_HEAD :: #string END
<head><style>.title          {text-align:left; margin-inline: 15vw; font-weight:800;    font-size:24px; }</style>
<style>.speaker-bold   {text-align:left; margin-inline: 35vw; font-weight:750;    font-size:16px;}</style>
<style>.speaker-nonbold{text-align:left; margin-inline: 35vw; font-weight:400;    font-size:16px;}</style>
<style>.dialog-bold    {text-align:left; margin-inline: 25vw; font-weight:400;    font-size:16px;}</style>
<style>.dialog-nonbold {text-align:left; margin-inline: 25vw; font-weight:100;    font-size:16px;}</style>
<style>.direction      {text-align:left; margin-inline: 15vw; font-style:italic;}</style>
<style>.keep-together  {break-inside:avoid;}</style>
</head>
END

// One speaker's turn: the name, then each run of spoken lines or of directions as a paragraph,
// lines in a run joined by line breaks.
append_turn_html :: (builder: *String_Builder, instants: [] Subtitles_Instant, emphasized: bool, display: string) {
    weight := ifx emphasized then "bold" else "nonbold";

    print(builder, "\n<p class=\"speaker-%\"><b>", weight);
    append_html_text(builder, display);
    append(builder, "</b></p>\n");

    run := Subtitles_Line.type.UNINITIALIZED;
    wrote := false;

    for instant: instants {
        if instant.speaker.count == 0 continue;

        for line: instant.lines {
            if line.type == .UNINITIALIZED continue;

            if line.type == run {
                append(builder, "<br>");
            } else {
                if run != .UNINITIALIZED append(builder, "</p>");
                if line.type == .DIRECTION append(builder, "<p class=\"direction\">");
                else print(builder, "<p class=\"dialog-%\">", weight);

                run = line.type;
            }

            append_html_text(builder, line.text);
            wrote = true;
        }
    }

    if run != .UNINITIALIZED append(builder, "</p>");
    if wrote append(builder, "\n");
}

Basic :: #import "Basic";

displayed_name :: (name: string, name_map: *H.Table(string, string)) -> string {
    if name_map {
        found, mapped := H.table_find(name_map, name);
        if found return mapped;
    }

    return name;
}

join_lines :: (lines: [] string) -> string {
    builder: String_Builder;

    defer free_buffers(*builder);

    for line, index: lines {
        if index > 0 append(*builder, "\n");
        append(*builder, line);
    }

    return builder_to_string(*builder);
}

// Subtitle text is plain text: characters that HTML reads as markup are written as entities.
append_html_text :: (builder: *String_Builder, text: string) {
    for byte: text {
        if byte == {
            case #char "&"; append(builder, "&amp;");
            case #char "<"; append(builder, "&lt;");
            case #char ">"; append(builder, "&gt;");
            case #char "\""; append(builder, "&quot;");
            case; append(builder, byte);
        }
    }
}
