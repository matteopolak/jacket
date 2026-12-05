// Dialogue scripts for games: sections of timed speech, stage directions and events. Load text
// with `load_subtitles_from_memory` or `load_subtitles_from_file`, write it with `serialize`, and
// turn sections into a reading page (`format_sections_as_html`) or a recording sheet
// (`format_sections_as_csv`).

#scope_module
// The number of the CSV line being read.
csv_line_number: int;
#scope_export
#scope_module
// The index of the CSV line being read within its section.
csv_line_index_within_section: int;
#scope_export

// Appends a recording script as CSV: a header row, then one row per speaker turn with its
// dialogue, directions and the wav file names to record into.
format_sections_as_csv :: (builder: *B.String_Builder, sections: [] *Subtitles_Section, name_map: *H.Table(string, string) = null) {
    format_sections_as_csv(builder, sections, name_map, *csv_line_number, *csv_line_index_within_section);
}

// Appends one section's CSV rows. See `format_sections_as_csv`.
format_section_as_csv :: (builder: *B.String_Builder, section: *Subtitles_Section, name_map: *H.Table(string, string) = null) {
    format_section_as_csv(builder, section, name_map, *csv_line_number, *csv_line_index_within_section);
}

// Writes the CSV row for one speaker's gathered lines, if any of them has text.
flush_csv_lines :: (builder: *B.String_Builder, section_name: string, name_map: *H.Table(string, string), _speaker_name: string, lines: [] string, directions: [] string) {
    flush_csv_lines(builder, section_name, name_map, _speaker_name, lines, directions, *csv_line_number, *csv_line_index_within_section);
}

#scope_file
B :: #import "Basic";
H :: #import "Hash_Table";
#load "subtitles.jai";
