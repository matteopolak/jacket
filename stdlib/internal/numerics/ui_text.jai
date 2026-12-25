// Returns `x` times the width of one em in `font`, in pixels.
//
// Returns 0 for `x == 0` without looking at `font`; any other `x` asserts that `font` is not null.
// Sources: [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-yhlocm7h0ny, 1:48:13]
em :: (x: float, font: *Font) -> float {
    if x == 0 return 0;
    assert(font != null, "em requires a font");
    return x * cast(float) font.em_width;
}

// Returns the width and height in pixels that `text` takes in `font`.
//
// The width is measured by the draw procedures' `prepare_text` callback; the height is the font's character
// height whatever the text. Asserts that the callback and `font` are set.
// Sources: [@valigo-2025-10-25-native-desktop-programming-immediate-mode-ui, 2:56:50], [@jblow-stream-2022-03-12-ui-situation, 1:46:18], [@jblow-stream-chaos-can-we-kill-him, 0:04:48]
text_size :: (font: *Font, text: string) -> (width: float, height: float) {
    assert(draw_procs.prepare_text != null, "text preparation callback required");
    width = cast(float) draw_procs.prepare_text(font, text);
    assert(font != null, "text_size requires a font");
    height = cast(float) font.character_height;

    return width, height;
}

// Returns the distance from the `y` edge of a rectangle `height` tall to the baseline of text in `font`, so
// that the text is centred vertically in it.
//
// Uses the font's largest ascender and descender plus its `y_offset_for_centering`.
// Sources: [@jblow-stream-2021-08-02-harvey-dent-can-we-trust-him, 0:22:34], [@jblow-stream-2021-08-02-harvey-dent-can-we-trust-him, 0:22:34]
default_text_baseline :: (font: *Font, height: float) -> float {
    assert(font != null, "default_text_baseline requires a font");
    ascender := abs(cast(float) font.max_ascender);
    descender := abs(cast(float) font.max_descender);
    offset := (height - ascender - descender) / 2 + cast(float) font.y_offset_for_centering;

    #if LEFT_HANDED return offset + ascender;
    else return offset + descender;
}

// Returns the `x` and `y` at which a label's text is drawn inside `r`.
//
// `x` follows `theme.alignment`: centred by default, or inset by `theme.alignment_pad_ems` from the left or
// right edge. `y` is `r.y` plus `theme.text_baseline_vertical_position` times `r.h` when that is finite, and
// `r.y` plus [default_text_baseline] otherwise.
// Sources: [@jblow-stream-2021-08-02-harvey-dent-can-we-trust-him, 0:03:49], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 2:59:49], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him-ikfxywdl5og, 0:04:05]
text_origin :: (theme: *Label_Theme, font: *Font, r: Rect, text_width: float) -> (x: float, y: float) {
    x = r.x + (r.w - text_width) / 2;
    if theme.alignment == .Left x = r.x + em(theme.alignment_pad_ems, font);
    if theme.alignment == .Right x = r.x + r.w - text_width - em(theme.alignment_pad_ems, font);
    if !isinf(theme.text_baseline_vertical_position) y = r.y + r.h * theme.text_baseline_vertical_position;
    else y = r.y + default_text_baseline(font, r.h);

    return x, y;
}

// Draws the text last prepared for `font` with its origin at the `x` and `y` of `r`, in `theme.text_color`.
//
// No alignment is applied and `r` only supplies the position and the clip: the draw is clipped to `r` unless
// `do_scissor` is false. Asserts that the draw callback is set.
// Sources: [@segcore/jai-protobuf, tools/protobuf-explorer.jai:273]
label_from_prepared_text :: (r: Rect, font: *Font, theme: *Label_Theme, do_scissor := true) {
    assert(draw_procs.draw_prepared_text != null, "text drawing callback required");
    if do_scissor push_scissor(r);
    draw_procs.draw_prepared_text(font, cast(s64) pixel(r.x), cast(s64) pixel(r.y), theme.text_color, theme.effects);
    if do_scissor pop_scissor();
}

// Draws `text` inside `r` using `theme` and returns the width in pixels the text needs.
//
// Draws nothing and returns 0 for empty text. The font is `theme.font`, else the default theme's font, else a
// bundled font sized to the height of `r`. The text is aligned by [text_origin] and clipped to `r` unless
// `do_scissor` is false.
// Sources: [@konnortimmons1297/code_searcher, code_search.jai:354], [@luisthiamnye/butterytaskbar2, config.jai:271], [@arjenwitteveen/jai-midi, examples/keys.jai:173]
label :: (r: Rect, text: string, theme: *Label_Theme, do_scissor := true) -> desired_width: float {
    if text.count == 0 return 0;

    assert(draw_procs.prepare_text != null && draw_procs.draw_prepared_text != null, "text callbacks required");
    font := theme.font;
    if font == null font = default_overall_theme.font;
    if font == null font = default_font_for_height(r.h);

    desired_width = cast(float) draw_procs.prepare_text(font, text, theme.effects);
    x, y := text_origin(theme, font, r, desired_width);

    if do_scissor push_scissor(r);

    draw_procs.draw_prepared_text(font, cast(s64) pixel(x), cast(s64) pixel(y), theme.text_color, theme.effects);
    if do_scissor pop_scissor();

    return desired_width;
}

// Draws `text` in `font` with its origin at pixel (`x`, `y`), without alignment or clipping.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:12:09], [@jblow-stream-2023-08-21-compiler, 1:14:28], [@jblow-stream-2023-01-31-compilermans, 0:03:12]
my_draw_text :: (font: *Font, x: s64, y: s64, text: string, color: Vector4, effects: Font_Effects = 0) {
    assert(draw_procs.prepare_text != null && draw_procs.draw_prepared_text != null);
    draw_procs.prepare_text(font, text, effects);
    draw_procs.draw_prepared_text(font, x, y, color, effects);
}

// Returns the vertical extent of a line of text whose baseline is at `text_y`, as `y0 <= y1`.
//
// The extent runs from the font's largest descender to its largest ascender, so the baseline lies inside it.
// Sources: [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 3:04:20], [@jblow-stream-2022-03-14-ui-situation, 0:11:54], [@jblow-stream-2021-08-04-harvey-dent-can-we-trust-him, 0:54:48]
get_y_range :: (font: *Font, text_y: float) -> (y0: float, y1: float) {
    assert(font != null, "get_y_range requires a font");
    ascender := abs(cast(float) font.max_ascender);
    descender := abs(cast(float) font.max_descender);

    #if LEFT_HANDED return text_y - ascender, text_y + descender;
    else return text_y - descender, text_y + ascender;
}

// Returns the `x` positions of the left and right edges of the part of `text` from byte `start_character` up
// to byte `end_character`, for text drawn from `text_x`.
//
// Both offsets are byte offsets, not character counts, and must be on character boundaries to give a sensible
// result. Asserts `0 <= start_character <= end_character <= text.count`.
// Sources: [@jblow-stream-2023-01-31-compilermans, 2:42:12], [@jblow-stream-2022-03-14-ui-situation, 0:25:09], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 0:06:02]
get_selection_endpoints :: (font: *Font, text: string, effect: Font_Effects, text_x: float, start_character: int, end_character: int) -> (x0: float, x1: float) {
    assert(start_character >= 0 && end_character >= start_character && end_character <= text.count);
    assert(draw_procs.prepare_text != null);
    return text_x + cast(float) draw_procs.prepare_text(font, .{ start_character, text.data }, effect), text_x + cast(float) draw_procs.prepare_text(font, .{ end_character, text.data }, effect);
}

// Returns the byte offset of the character boundary nearest to the horizontal position `cursor_x`, for text
// drawn from `current_frame_text_x`.
//
// A position left of the middle of the first character gives 0, and one right of the middle of the last gives
// `text.count`.
// Sources: [@jblow-stream-2022-03-14-ui-situation, 0:32:34], [@jblow-stream-2023-01-31-compilermans, 2:43:05], [@jblow-stream-2023-01-31-double-tap-ez-clap, 2:34:21]
get_insert_point_for_cursor :: (state: *Text_Input_State, font: *Font, text: string, current_frame_text_x: float, cursor_x: int, effect: Font_Effects, glyphs_prepped := false) -> int {
    assert(draw_procs.prepare_text != null);
    i := 0;
    previous_width: float = 0;

    while i < text.count {
        next := seek_right_character(text, i);
        width := cast(float) draw_procs.prepare_text(font, .{ next, text.data }, effect);

        if cast(float) cursor_x - current_frame_text_x < (previous_width + width) / 2 return i;

        i = next;
        previous_width = width;
    }

    return text.count;
}

// Returns a copy of `s` with every malformed UTF-8 byte replaced by U+FFFD and every NUL byte removed.
//
// Valid sequences are kept as they are. Overlong forms, surrogates and values above U+10FFFF count as
// malformed. The result is allocated with the context allocator and the caller frees it with `free`.
// Sources: [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu, 0:21:04]
sanitize :: (s: string) -> string {
    // Replace malformed UTF-8 with U+FFFD and drop NUL; preserve valid byte sequences.
    builder: String_Builder;

    defer free_buffers(*builder);
    i := 0;
    while i < s.count {
        n := utf8_sequence_length(s, i);
        if n == 0 {
            append(*builder, "�");
            i += 1;
        } else {
            if s[i] != 0 append(*builder, s.data + i, n);
            i += n;
        }
    }

    return builder_to_string(*builder);
}

// Returns the byte offset of the start of the character before byte offset `_point`.
//
// `_point` is clamped to `0..s.count`, and 0 is returned at the start. Steps back over continuation bytes
// without validating the sequence.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:19:39], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:54:17], [@jblow-stream-2022-03-14-ui-situation, 0:25:04]
seek_left_one_utf8_character :: (s: string, _point: int) -> int {
    i := clamp(_point, 0, s.count);
    if i == 0 return 0;

    i -= 1;
    while i > 0 && (s[i] & 0xc0) == 0x80 i -= 1;

    return i;
}

// Returns the byte offset of the start of the word before byte offset `point`.
//
// Skips whitespace to the left of `point`, then the non-whitespace run before it. Returns 0 when there is no
// earlier word.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:20:02], [@jblow-stream-2025-03-19-macrodata-refinement, 1:20:02], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:54:22]
seek_left_one_word :: (s: string, point: int) -> int {
    i := clamp(point, 0, s.count);
    while i > 0 && is_space(s[seek_left_one_utf8_character(s, i)]) i = seek_left_one_utf8_character(s, i);
    while i > 0 && !is_space(s[seek_left_one_utf8_character(s, i)]) i = seek_left_one_utf8_character(s, i);
    return i;
}

// Returns the byte offset of the start of the word after byte offset `point`.
//
// Skips the rest of the current word, then the whitespace after it. Returns `s.count` when no later word
// starts.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:20:22], [@jblow-stream-2023-01-31-double-tap-ez-clap, 0:24:24], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:53:32]
seek_right_one_word :: (s: string, point: int) -> int {
    i := clamp(point, 0, s.count);
    while i < s.count && !is_space(s[i]) i = seek_right_character(s, i);
    while i < s.count && is_space(s[i]) i = seek_right_character(s, i);
    return i;
}

// Splits `s` at every newline byte (10) and returns the lines without the newlines.
//
// Each line points into `s` and is not copied. A string with no newline gives one line, and a trailing
// newline gives a final empty line. A carriage return stays in its line. When `between_lines_string` is not
// empty it is inserted as its own element after every line except the last. The array is allocated with the
// context allocator and the caller frees its `data`.
// Sources: [@jblow-stream-2023-01-31-double-tap-ez-clap, 0:24:19], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:53:32], [@jblow-stream-2022-03-14-ui-situation, 0:25:09]
break_into_lines :: (s: string, between_lines_string := "") -> [] string {
    result: [..] string;
    start := 0;

    for byte, i: s if byte == 10 {
        array_add(*result, string.{ i - start, s.data + start });
        if between_lines_string.count > 0 array_add(*result, between_lines_string);
        start = i + 1;
    }

    array_add(*result, string.{ s.count - start, s.data + start });

    return .{ result.count, result.data };
}

// Moves the cursor of `state` into the text and onto a character boundary.
//
// Clamps `insert_point` to `0..text.count`, then steps back over continuation bytes to the start of the
// character it was inside.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:12:09], [@jblow-stream-2023-08-21-compiler, 1:14:28], [@jblow-stream-2023-01-31-compilermans, 0:03:12]
clamp_insert_point :: (state: *Text_Input_State) {
    state.insert_point = clamp(state.insert_point, 0, state.text.count);
    while state.insert_point > 0 && state.insert_point < state.text.count && (state.text[state.insert_point] & 0xc0) == 0x80 state.insert_point -= 1;
}

// Replaces the text of `state` with `_s` and puts the cursor at the end.
//
// Sanitizes `_s` as [set_text] does, and records it as the text that [text_input] restores on Escape.
// Sources: [@katajisto/trueno, src/editor/picker.jai:30], [@danieltan1517/chess-jai, ui.jai:1205]
set_input :: (state: *Text_Input_State, _s: string) {
    set_text(state, _s);
    state.insert_point = state.text.count;
}

// Replaces the text of `state` with a sanitized copy of `s`.
//
// Copies into the state's own buffer, so `s` may point into the old text. Asserts that the result fits in
// `Text_Input_State.MAX_BUFFER_SIZE` bytes. The cursor is kept but clamped to a character boundary; no
// [Text_Result_Action] is raised. When `replace_pre_modification_text` is true, `pre_modification_text`
// becomes a copy of the new text.
// Sources: [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu, 2:35:28], [@valignatev/hitboxer, main.jai:1329], [@rluba/smash, smash.jai:78]
set_text :: (state: *Text_Input_State, s: string, replace_pre_modification_text := true) {
    cleaned := sanitize(s);

    defer free(cleaned);
    assert(cleaned.count <= state.MAX_BUFFER_SIZE, "text input capacity exceeded");
    // cleaned is separately owned, so aliasing the input buffer is safe.
    memcpy(state.input_buffer.data, cleaned.data, cleaned.count);
    state.text = .{ cleaned.count, state.input_buffer.data };
    clamp_insert_point(state);

    if replace_pre_modification_text {
        free(state.pre_modification_text);
        state.pre_modification_text = copy_string(state.text);
    }
}

// Empties the text of `state`, puts the cursor at 0 and clears the selection.
//
// Raises no [Text_Result_Action] and leaves the history alone.
// Sources: [@jblow-stream-2022-03-14-ui-situation, 0:25:25], [@farzher/clipman, src/main.jai:270]
clear_text :: (state: *Text_Input_State) {
    state.text = .{ 0, state.input_buffer.data };
    state.insert_point = 0;
    deselect(*state.selection);
}

// Inserts `s` at the end of the text of `state` with [insert_text], clearing any selection first so that nothing is
// replaced.
//
// Logs an error and asserts when the text would exceed `Text_Input_State.MAX_BUFFER_SIZE` bytes.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:18:22], [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 1:43:31], [@jblow-stream-2022-03-13-ui-situation, 3:36:00]
append_text :: (state: *Text_Input_State, s: string) {
    deselect(*state.selection);
    state.insert_point = state.text.count;
    inserted := insert_text(state, s);
    if !inserted {
        context.logger("text input capacity exceeded\n", context.logger_data, Log_Info.{ common_flags = .ERROR });
        assert(false, "text input capacity exceeded");
    }
}

// Inserts a sanitized copy of `s` at the cursor, replacing the selection if there is one, and returns whether
// it fit.
//
// Returns false and changes nothing when the result would exceed `Text_Input_State.MAX_BUFFER_SIZE` bytes.
// On success the cursor moves after the inserted text, the selection is cleared and `.TEXT_MODIFIED` is
// raised.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:15:33], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:51:35], [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 1:43:31]
insert_text :: (state: *Text_Input_State, s: string) -> bool {
    cleaned := sanitize(s);

    defer free(cleaned);
    lo, hi := selection_range(state);
    if state.text.count - (hi - lo) + cleaned.count > state.MAX_BUFFER_SIZE return false;

    old_count := state.text.count;
    tail := old_count - hi;
    // Moving backward handles overlapping source and destination ranges.
    i := tail;

    while i > 0 {
        i -= 1;
        state.input_buffer[lo + cleaned.count + i] = state.input_buffer[hi + i];
    }

    memcpy(state.input_buffer.data + lo, cleaned.data, cleaned.count);
    state.text = .{ old_count - (hi - lo) + cleaned.count, state.input_buffer.data };
    state.insert_point = lo + cleaned.count;
    deselect(*state.selection);
    state.pending_result_actions |= .TEXT_MODIFIED;

    return true;
}

// Returns the text of `state`.
//
// The string points into the state's buffer and is valid until the text next changes; copy it to keep it.
// Sources: [@danieltan1517/chess-jai, ui.jai:1198], [@danieltan1517/orange-xiangqi, ui.jai:921], [@rluba/smash, smash.jai:353]
get_result :: (state: *Text_Input_State) -> string {
    return state.text;
}

// Empties `state`, discards its pending result actions and deactivates it.
// Sources: [@jblow-stream-2022-07-16-late-night-hotep-jesus-fan-club, 0:13:25], [@jblow-stream-2022-03-14-ui-situation, 0:24:14], [@jblow-stream-2022-03-13-ui-situation, 0:19:49]
reset :: (state: *Text_Input_State) {
    clear_text(state);
    state.pending_result_actions = 0;
    state.active = false;
    active_widget_remove(*state.widget);
}

// Makes `state` the active input, deactivating other active widgets.
//
// Saves a copy of the current text as the text Escape restores and the history falls back to.
// Sources: [@jblow-stream-2022-03-14-ui-situation, 2:11:28], [@katajisto/trueno, src/editor/console.jai:198], [@farzher/clipman, src/main.jai:135]
activate :: (state: *Text_Input_State) {
    active_widget_deactivate_all(*state.widget);
    state.active = true;
    free(state.last_saved_input);
    state.last_saved_input = copy_string(state.text);
    active_widget_add(*state.widget);
}

// Starts a selection at the cursor if there is none.
//
// The new selection is empty, with both ends at the cursor's byte offset. Does nothing when a selection is
// already active.
// Sources: [@nick-celestin-zizic/rodoslov, main.jai:736]
start_selecting :: (state: *Text_Input_State) {
    if state.selection.active return;

    state.selection.active = true;
    state.selection.start_line = 0;
    state.selection.end_line = 0;
    state.selection.start_character = state.insert_point;
    state.selection.end_character = state.insert_point;
}

// Marks `selection` as not active and resets its lines to -1; the character offsets are left as they were.
// Sources: [@jblow-stream-2022-03-14-ui-situation, 0:24:32], [@jblow-stream-2022-03-13-ui-situation, 1:13:09], [@jblow-stream-2021-08-04-harvey-dent-can-we-trust-him, 0:54:48]
deselect :: (selection: *Selection) {
    selection.active = false;
    selection.start_line = -1;
    selection.end_line = -1;
}

// Sets `selection.active` to whether its start and end differ, in line or in character offset.
// Sources: [@jblow-stream-2023-01-31-compilermans, 2:42:12], [@jblow-stream-2023-01-31-compilermans, 2:42:12], [@jblow-stream-2023-01-31-double-tap-ez-clap, 0:03:48]
selection_was_modified :: (selection: *Selection) {
    selection.active = selection.start_character != selection.end_character || selection.start_line != selection.end_line;
}

// Selects the whole text of `state` and puts the cursor at the end.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:12:16], [@jblow-stream-2023-01-31-compilermans, 2:42:36], [@jblow-stream-2022-03-13-ui-situation, 0:23:12]
select_all :: (state: *Text_Input_State) {
    state.selection = .{ 0, 0, 0, state.text.count, true };
    state.insert_point = state.text.count;
}

// Writes the selected bytes to the clipboard, and removes them from the text when `cut` is true.
//
// Does nothing when nothing is selected.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:12:16], [@jblow-stream-2023-01-31-compilermans, 2:42:40], [@jblow-stream-2022-03-13-ui-situation, 0:23:12]
copy_selection_to_clipboard :: (state: *Text_Input_State, cut := false) {
    lo, hi := selection_range(state);
    if lo == hi return;

    clipboard_write(string.{ hi - lo, state.text.data + lo });

    if cut erase_selection(state);
}

// Inserts the clipboard text at the cursor with [insert_text], replacing the selection.
//
// A result that would not fit is refused: the text stays as it was and the refusal is written to standard error.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:12:16], [@jblow-stream-2023-01-31-compilermans, 2:42:46], [@jblow-stream-2022-03-13-ui-situation, 0:23:12]
insert_clipboard_at_cursor :: (state: *Text_Input_State) {
    clipboard := clipboard_read();

    defer free(clipboard);
    insert_user_text(state, clipboard);
}

// Moves the cursor one character left, to the previous character boundary.
//
// With `want_selection` the selection is extended from where the cursor was; without it the selection is
// cleared. The same holds for the other `move_cursor_` procedures.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:17:17], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:54:22], [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 1:49:21]
move_cursor_left :: (state: *Text_Input_State, want_selection := false) {
    move_cursor(state, seek_left_one_utf8_character(state.text, state.insert_point), want_selection);
}

// Moves the cursor one character right, to the next character boundary.
//
// See [move_cursor_left] for `want_selection`.
// Sources: [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:54:22], [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu, 3:11:33], [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-yhlocm7h0ny, 0:01:09]
move_cursor_right :: (state: *Text_Input_State, want_selection := false) {
    move_cursor(state, seek_right_character(state.text, state.insert_point), want_selection);
}

// Moves the cursor to the start of the previous word.
//
// See [move_cursor_left] for `want_selection`.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:12:24], [@jblow-stream-2023-01-31-double-tap-ez-clap, 0:17:49], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:52:05]
move_cursor_left_by_word :: (state: *Text_Input_State, want_selection := false) {
    move_cursor(state, seek_left_one_word(state.text, state.insert_point), want_selection);
}

// Moves the cursor to the start of the next word, or to the end of the text after the last word.
//
// See [move_cursor_left] for `want_selection`.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:12:16], [@jblow-stream-2023-01-31-double-tap-ez-clap, 0:17:49], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:54:58]
move_cursor_right_by_word :: (state: *Text_Input_State, want_selection := false) {
    move_cursor(state, seek_right_one_word(state.text, state.insert_point), want_selection);
}

// Moves the cursor to the start of the text.
//
// See [move_cursor_left] for `want_selection`.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:12:19], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:51:40], [@jblow-stream-2022-03-13-ui-situation, 0:23:12]
move_cursor_to_beginning :: (state: *Text_Input_State, want_selection := false) {
    move_cursor(state, 0, want_selection);
}

// Moves the cursor to the end of the text.
//
// See [move_cursor_left] for `want_selection`.
// Sources: [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:54:58], [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu, 3:11:17], [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-yhlocm7h0ny, 0:01:09]
move_cursor_to_end :: (state: *Text_Input_State, want_selection := false) {
    move_cursor(state, state.text.count, want_selection);
}

// Sets the text of `state` to the history entry at `command_history_index`, or to the text saved by
// [activate] when the index is outside the history.
// Sources: [@valigo-2025-11-19-integrating-more-opengl-live-jai-programming, 0:38:06], [@jblow-stream-2025-03-19-macrodata-refinement, 1:19:39], [@jblow-stream-2023-01-31-double-tap-ez-clap, 0:25:40]
refresh_input_from_history :: (state: *Text_Input_State) {
    if state.command_history_index >= 0 && state.command_history_index < state.command_history.count set_input(state, state.command_history[state.command_history_index]);
    else set_input(state, state.last_saved_input);
}

// Shows the previous history entry, stopping at the oldest.
//
// Does nothing when the history is empty.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:12:16], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:51:35], [@jblow-stream-2022-03-14-ui-situation, 2:38:08]
navigate_history_backward :: (state: *Text_Input_State) {
    if state.command_history.count == 0 return;
    state.command_history_index = max(0, state.command_history_index - 1);
    refresh_input_from_history(state);
}

// Shows the next history entry; past the newest it restores the text saved by [activate]. Does nothing
// when no history entry is shown.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:12:16], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:51:35], [@jblow-stream-2022-03-13-ui-situation, 0:23:12]
navigate_history_forward :: (state: *Text_Input_State) {
    // Past the newest entry there is nothing to leave: the text is what the user typed.
    if state.command_history_index >= state.command_history.count return;

    state.command_history_index = min(state.command_history.count, state.command_history_index + 1);
    refresh_input_from_history(state);
}

#if LEFT_HANDED {
    // Deletes the selection, or the character before the cursor, or the word before it when `by_word` is true.
    // Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:19:22]
    backspace_from_cursor :: (state: *Text_Input_State, by_word := false) {
        delete_left(state, by_word);
    }
} else {
    // Deletes the selection, or the character before the cursor.
    // Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:19:22]
    backspace_from_cursor :: (state: *Text_Input_State) {
        delete_left(state, false);
    }
}

// Handles the Enter key: finishes the input, or inserts a newline when `shift_pressed` is true.
//
// Finishing raises `.ENTERED`, appends a copy of the text to the history, points the history index past its
// end and deactivates the input.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:13:07], [@jblow-stream-2022-07-28-pressing-keys-computer-keyboard, 2:51:35], [@jblow-stream-2022-03-13-ui-situation, 0:23:12]
press_enter :: (state: *Text_Input_State, shift_pressed := false) {
    if shift_pressed {
        insert_user_text(state, "\n");
        return;
    }

    state.pending_result_actions |= .ENTERED;
    array_add(*state.command_history, copy_string(state.text));
    state.command_history_index = state.command_history.count;
    state.active = false;
    active_widget_remove(*state.widget);
}

// Handles the Escape key: restores the text saved by [activate], raises `.ESCAPED` and deactivates the input.
// Sources: [@jblow-stream-2025-03-19-macrodata-refinement, 1:13:07], [@jblow-stream-2025-03-19-macrodata-refinement, 1:13:07]
press_escape :: (state: *Text_Input_State) {
    state.pending_result_actions |= .ESCAPED;
    set_text(state, state.last_saved_input, false);
    state.active = false;
    active_widget_remove(*state.widget);
}

// Handles the Tab key by cycling through the completions of the state's `auto_complete`.
//
// Calls `auto_complete.proc` with the text as it was typed before the first Tab of the cycle and replaces the text
// with the next match, or the previous one when `shift_pressed` is true, then raises `.TEXT_MODIFIED`. A Tab after
// a Tab continues the cycle; any other change of the text starts a new one. Leaves the text alone when there is no
// completion procedure or no match.
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 1:50:01], [@jblow-stream-2022-03-13-ui-situation, 1:08:16], [@jblow-stream-2021-07-31-harvey-dent-can-we-trust-him, 0:05:36]
press_tab :: (state: *Text_Input_State, shift_pressed := false) {
    state.tab_pressed = true;
    if state.auto_complete.proc == null return;

    if state.completion_text.count == 0 || state.text != state.completion_text {
        free(state.completion_prefix);
        state.completion_prefix = copy_string(state.text);
        state.match_selection = -1;
    }

    matches, longest := state.auto_complete.proc(state.completion_prefix, state.auto_complete.data);

    state.match_array = matches;
    state.match_length = matches.count;
    state.longest_match = longest;
    if matches.count == 0 return;

    if shift_pressed {
        if state.match_selection < 0 state.match_selection = 0;
        state.match_selection = (state.match_selection + matches.count - 1) % matches.count;
    } else state.match_selection = (state.match_selection + 1) % matches.count;

    set_input(state, matches[state.match_selection]);
    free(state.completion_text);
    state.completion_text = copy_string(state.text);
    state.completion_change_time = current_time;
    state.pending_result_actions |= .TEXT_MODIFIED;
}

// Deactivates the [Text_Input_State] that `widget` belongs to; stored as its `deactivate_proc`.
// Sources: [@jblow-stream-2023-01-31-compilermans, 2:43:23], [@jblow-stream-2023-01-31-double-tap-ez-clap, 0:17:59], [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 1:50:01]
text_input_deactivate :: (widget: *Active_Widget) {
    state := cast(*Text_Input_State) widget;
    state.active = false;
}

// Applies one input event to `state`; ignored while the input is inactive or disabled.
//
// A text event inserts its character as UTF-8, and one that is not a valid Unicode scalar is rejected with a
// message on standard error. Key presses act as follows:
// - Backspace and Delete: delete a character, or a word with Ctrl.
// - Left and Right: move the cursor, by word with Ctrl; Shift extends the selection.
// - Home and End: move to the start or end; Shift extends the selection.
// - Up and Down: step through the history.
// - Enter, Escape and Tab: see [press_enter], [press_escape] and [press_tab].
// - Ctrl or Cmd with A, C, X and V: select all, copy, cut and paste.
// Sources: [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him-envti7swcmu, 2:35:22], [@farzher/clipman, src/main.jai:206]
handle_event :: (state: *Text_Input_State, event: Event) {
    if !state.active || state.disabled return;

    state.last_keypress_time = current_time;

    if event.type == .TEXT_INPUT {
        buffer: [4] u8;
        n := encode_utf8(event.utf32, *buffer);

        if n > 0 insert_user_text(state, string.{ n, buffer.data });
        else print("GetRect text input: invalid Unicode scalar rejected\n", to_standard_error = true);

        return;
    }

    if event.type != .KEYBOARD || event.key_pressed == 0 return;

    if event.key_code == {
        case .BACKSPACE; delete_left(state, event.ctrl_pressed);
        case .DELETE; delete_right(state, event.ctrl_pressed);
        case .ARROW_LEFT;
            if event.ctrl_pressed move_cursor_left_by_word(state, event.shift_pressed);
            else move_cursor_left(state, event.shift_pressed);
        case .ARROW_RIGHT;
            if event.ctrl_pressed move_cursor_right_by_word(state, event.shift_pressed);
            else move_cursor_right(state, event.shift_pressed);
        case .HOME; move_cursor_to_beginning(state, event.shift_pressed);
        case .END; move_cursor_to_end(state, event.shift_pressed);
        case .ARROW_UP; navigate_history_backward(state);
        case .ARROW_DOWN; navigate_history_forward(state);
        case .ENTER; press_enter(state, event.shift_pressed);
        case .ESCAPE; press_escape(state);
        case .TAB; press_tab(state, event.shift_pressed);
        case;
            if event.ctrl_pressed || event.cmd_meta_pressed {
                key := cast(int) event.key_code;
                if key == #char "A" select_all(state);
                if key == #char "C" copy_selection_to_clipboard(state);
                if key == #char "X" copy_selection_to_clipboard(state, true);
                if key == #char "V" insert_clipboard_at_cursor(state);
            }
    }
}

// Draws a single-line text input in `_r` and returns what the user did this frame.
//
// `inert_text` is the text shown while the input is inactive; when the program passes a different string
// later, the input takes it as its new text. The state is found from the call location `loc` and
// `identifier`, so inputs made from one call site need distinct identifiers. A null `theme` selects the
// default theme. `input_action` can activate or deactivate the input from code; a click outside does not deactivate it.
//
// Returns:
// - result_action: what happened since the last call: `.ENTERED`, `.ESCAPED` and `.TEXT_MODIFIED`.
// - new_string: the current text. It points into the state's buffer and is valid until the text next
//   changes.
// - state: the input's state.
// Sources: [@jblow-stream-2022-03-13-ui-situation-uzs406dpshe, 0:23:19], [@jblow-stream-2021-07-30-harvey-dent-can-we-trust-him, 0:52:34], [@jblow-stream-2023-01-31-double-tap-ez-clap, 3:45:43]
text_input :: (_r: Rect, inert_text: string, theme: *Text_Input_Theme, identifier: s64 = 0, loc := #caller_location,input_action: Text_Input_Action = 0, auto_complete: Auto_Complete = .{}) -> (result_action: Text_Result_Action, new_string: string, state: *Text_Input_State) {
    if theme == null theme = *default_overall_theme.text_input_theme;

    created: bool;
    state, created = find_or_create_state(Text_Input_State, get_hash(loc, identifier));
    state.rect = _r;
    state.auto_complete = auto_complete;
    state.deactivate_proc = text_input_deactivate;
    state.serial_events_proc = text_field_consume_events;
    state.check_for_activation_proc = text_field_claims_event;
    if created || (!state.active && state.last_inert_text != inert_text) {
        set_input(state, inert_text);
        remember_inert_text(state, inert_text);
    }

    pressed := (get_status_flags(_r, *state.widget) & .PRESSED) != 0;
    if pressed click_consumed = true;
    if (pressed || (input_action & .ACTIVATE) != 0) && !state.active activate(state);

    if (input_action & .DEACTIVATE) != 0 {
        state.active = false;
        active_widget_remove(*state.widget);
    }

    result_action = state.pending_result_actions;
    state.pending_result_actions = 0;
    draw(state, _r, theme, identifier, loc);

    return result_action, state.text, state;
}

// Draws the background of a text input in `r`, in its pressed look while `active` is true.
// Sources: [@jblow-stream-2022-07-09-lets-experiment-most-scary-tearunners-flavors, 1:25:22], [@jblow-stream-2022-03-14-ui-situation, 0:24:32], [@jblow-stream-2022-03-13-ui-situation, 0:23:12]
draw_text_input_background :: (r: Rect, theme: *Text_Input_Theme, state: *Text_Input_State, active := false, changed := false) {
    state.base.rect = r;
    if active state.base.pressed_factor = 1;
    else state.base.pressed_factor = 0;
    core_draw_button(r, "", *state.base, state.base.status, *theme.button_theme, null);
}

// Draws `state` in `r`: the background, then its text, with the selection and the cursor while it is active.
// Text too wide for `r` is scrolled so that the cursor stays in view; inactive, it shows from its start.
//
// Does not read events or change the text. A null `theme` selects the default theme.
// Sources: [@jblow-stream-2022-03-13-ui-situation-uzs406dpshe, 2:17:41], [@valignatev/hitboxer, ui.jai:419], [@clorl/graph.jai, main.jai:30]
draw :: (state: *Text_Input_State, r: Rect, theme: *Text_Input_Theme = null, identifier: s64 = 0, loc := #caller_location) {
    if theme == null theme = *default_overall_theme.text_input_theme;
    state.rect = r;
    draw_text_input_background(r, theme, state, state.active, (state.pending_result_actions & .TEXT_MODIFIED) != 0);
    draw_text_input_contents(r, theme, state);
}

#scope_module
draw_text_input_contents :: (r: Rect, theme: *Text_Input_Theme, state: *Text_Input_State) {
    text := state.text;
    style := *theme.label_theme;

    if !text.count && !state.active return;

    font := style.font;
    if font == null font = default_overall_theme.font;
    if font == null font = default_font_for_height(r.h);

    // Without the means to measure text there is nowhere to put a cursor; `label` asks for them when there is text.
    if draw_procs.prepare_text == null || font == null {
        label(r, text, style);
        return;
    }

    width_of :: (font: *Font, text: string, style: *Label_Theme) -> float {
        if !text.count return 0;
        return cast(float) draw_procs.prepare_text(font, text, style.effects);
    }

    lo, hi := selection_range(state);
    insert := clamp(state.insert_point, 0, text.count);
    width := width_of(font, text, style);
    cursor_x := width_of(font, .{ insert, text.data }, style);
    cursor_ems := ifx insert < text.count then theme.cursor_width_inside_text else theme.cursor_width_outside_text;
    cursor_width := max(1.0, em(cursor_ems, font));
    margin := min(em(style.alignment_pad_ems, font), r.w / 4);
    room := r.w - 2 * margin - cursor_width;
    x, y := text_origin(style, font, r, width);

    if width > room {
        scroll: float = 0;

        if state.active {
            scroll = min(max(state.camera_x, cursor_x - room), cursor_x);
            scroll = clamp(scroll, 0.0, width - room);
        }

        state.camera_x = scroll;
        x = r.x + margin - scroll;
    } else state.camera_x = 0;

    low, high := get_y_range(font, y);

    push_scissor(r);

    fill :: (rect: Rect, color: Vector4) {
        if draw_procs.set_shader_for_color != null draw_procs.set_shader_for_color(true);
        rounded_fill(rect, 0, .{}, color);
    }

    if state.active && state.selection.active && hi > lo {
        start := width_of(font, .{ lo, text.data }, style);
        end := width_of(font, .{ hi, text.data }, style);
        fill(.{ x + start, low, end - start, high - low }, theme.selection_color);
    }

    if text.count && draw_procs.draw_prepared_text != null {
        draw_procs.prepare_text(font, text, style.effects);
        draw_procs.draw_prepared_text(font, cast(s64) pixel(x), cast(s64) pixel(y), style.text_color, style.effects);
    }

    if state.active fill(.{ x + cursor_x, low, cursor_width, high - low }, theme.cursor_color);

    pop_scissor();
}

insert_user_text :: (state: *Text_Input_State, text: string) {
    if !insert_text(state, text) {
        print("GetRect text input: rejected input because capacity was exceeded\n", to_standard_error = true);
    }
}

utf8_sequence_length :: (s: string, i: int) -> int {
    b := s[i];
    if b < 0x80 return 1;

    n := 0;
    if b >= 0xc2 && b <= 0xdf n = 2;
    else if b >= 0xe0 && b <= 0xef n = 3;
    else if b >= 0xf0 && b <= 0xf4 n = 4;
    else return 0;
    if i + n > s.count return 0;
    for k: 1..n - 1 if (s[i + k] & 0xc0) != 0x80 return 0;
    if n == 3 && ((b == 0xe0 && s[i + 1] < 0xa0) || (b == 0xed && s[i + 1] >= 0xa0)) return 0;
    if n == 4 && ((b == 0xf0 && s[i + 1] < 0x90) || (b == 0xf4 && s[i + 1] >= 0x90)) return 0;

    return n;
}

seek_right_character :: (s: string, i: int) -> int {
    if i >= s.count return s.count;
    n := utf8_sequence_length(s, max(0, i));
    return min(s.count, max(0, i) + max(1, n));
}

selection_range :: (state: *Text_Input_State) -> (int, int) {
    clamp_insert_point(state);
    if !state.selection.active return state.insert_point, state.insert_point;
    return clamp(min(state.selection.start_character, state.selection.end_character), 0, state.text.count), clamp(max(state.selection.start_character, state.selection.end_character), 0, state.text.count);
}

erase_selection :: (state: *Text_Input_State) {
    lo, hi := selection_range(state);
    if lo == hi return;

    i := hi;
    while i < state.text.count {
        state.input_buffer[lo + i - hi] = state.input_buffer[i];
        i += 1;
    }

    state.text.count -= hi - lo;
    state.insert_point = lo;
    deselect(*state.selection);
    state.pending_result_actions |= .TEXT_MODIFIED;
}

move_cursor :: (state: *Text_Input_State, point: int, want_selection: bool) {
    if want_selection start_selecting(state);
    else deselect(*state.selection);

    state.insert_point = clamp(point, 0, state.text.count);
    clamp_insert_point(state);
    if want_selection state.selection.end_character = state.insert_point;
}

delete_left :: (state: *Text_Input_State, word: bool) {
    if state.selection.active {
        erase_selection(state);
        return;
    }

    start_selecting(state);
    if word state.selection.start_character = seek_left_one_word(state.text, state.insert_point);
    else state.selection.start_character = seek_left_one_utf8_character(state.text, state.insert_point);

    erase_selection(state);
}

delete_right :: (state: *Text_Input_State, word: bool) {
    if state.selection.active {
        erase_selection(state);
        return;
    }

    start_selecting(state);
    if word state.selection.end_character = seek_right_one_word(state.text, state.insert_point);
    else state.selection.end_character = seek_right_character(state.text, state.insert_point);

    erase_selection(state);
}

encode_utf8 :: (cp: u32, buffer: *[4] u8) -> int {
    if cp == 0 || cp > 0x10ffff || (cp >= 0xd800 && cp <= 0xdfff) return 0;

    if cp < 0x80 {
        buffer.*[0] = cast(u8) cp;
        return 1;
    }

    if cp < 0x800 {
        buffer.*[0] = cast(u8) (0xc0 | (cp >> 6));
        buffer.*[1] = cast(u8) (0x80 | (cp & 63));
        return 2;
    }

    if cp < 0x10000 {
        buffer.*[0] = cast(u8) (0xe0 | (cp >> 12));
        buffer.*[1] = cast(u8) (0x80 | ((cp >> 6) & 63));
        buffer.*[2] = cast(u8) (0x80 | (cp & 63));
        return 3;
    }

    buffer.*[0] = cast(u8) (0xf0 | (cp >> 18));
    buffer.*[1] = cast(u8) (0x80 | ((cp >> 12) & 63));
    buffer.*[2] = cast(u8) (0x80 | ((cp >> 6) & 63));
    buffer.*[3] = cast(u8) (0x80 | (cp & 63));

    return 4;
}

#scope_module

// Text whose theme names no font is drawn with the `default_font` given to `ui_init`, or with
// Noto Sans when none was given, at a pixel height that follows the rectangle it is drawn in.
DEFAULT_FONT_HEIGHT_FRACTION :: 0.6;

// The font file shipped beside the standard library (`internal/fonts`, under its own OFL licence).
BUNDLED_FONT :: #run,host read_bundled_font();

read_bundled_font :: () -> string {
    path := tprint("%../fonts/NotoSans-Regular.ttf", #filepath);
    data, ok := Font_File.read_entire_file(path);
    assert(ok, "GetRect could not read its default font at %", path);
    return data;
}

Font_File :: #import "File";

default_font_data: string;
default_fonts: [..] Default_Font;

Default_Font :: struct {
    pixel_height: int;
    font: *Font;
}

// The default font at the size for a rectangle `height` tall, loaded once per size. Null when
// `ui_init` has not run or the draw procedures cannot load fonts.
default_font_for_height :: (height: float) -> *Font {
    if default_font_data.count == 0 || draw_procs.get_font_at_size == null return null;

    pixel_height := max(1, cast(int) (height * DEFAULT_FONT_HEIGHT_FRACTION + 0.5));
    for default_fonts if it.pixel_height == pixel_height return it.font;

    font := draw_procs.get_font_at_size(cast([] u8) default_font_data, pixel_height);

    array_add(*default_fonts, .{ pixel_height, font });

    return font;
}
