# Text buffer

`Extensions/Text_Buffer` is an editable UTF-8 buffer for editors, a piece table with line lookup, undo and redo and grapheme and word movement, and is the text model of the [UI](ui.md) text widgets and the example editor.

```jai
#import "Basic";
#import "Extensions/Text_Buffer";

main :: () {
    buffer: Text_Buffer;
    defer free_buffer(*buffer);
    set_text(*buffer, "hello world\nsecond line");

    insert(*buffer, 5, ",");
    print("% | % lines\n", line_text(*buffer, 0), line_count(*buffer));
    undo(*buffer);
    print("%\n", line_text(*buffer, 0));
    print("% %\n", line_of_offset(*buffer, 14), next_word(line_text(*buffer, 0), 0));
}
```

```text
hello, world | 2 lines
hello world
1 5
```

Offsets are bytes, so move with the grapheme functions to keep cursors on boundaries, and what `line_text` and `text_range` return is invalid after the next edit. Each edit is recorded as `(offset, removed, inserted, group)` with adjacent typing or deletion merging into one undo step; `begin_group` and `end_group` make several edits one step and `seal_undo`, to be called when the cursor moves, stops merging.

`watch_changes(buffer, data, proc)` calls `proc` after every change with the offset and the bytes removed and inserted, undo and redo reporting each step and `set_text` the whole text replaced; `moved_offset` says where a position is after a change, for carets and selections that follow the text, and `stop_watching` removes a watcher. The grapheme helpers are re-exported from [Unicode](unicode.md) and follow its extended cluster rules, the second result reporting invalid UTF-8 or limits, and moving backwards backs up to a guaranteed boundary, which keeps regional indicator pairs and long combining sequences right. Words go by character class, and `graphemes.jai` decodes with replacement characters for rendering.

Loaded text stays in `original`, never modified, typing goes into `added`, append only, `pieces` are ordered `{from_added, start, length}` runs of which an edit splits at most two, and `line_starts` is a sorted array of offsets, so `line_of_offset` is a binary search.
