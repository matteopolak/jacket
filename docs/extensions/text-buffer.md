# Text buffer

An editable UTF-8 buffer for editors. It is a piece table with line lookup, undo and redo, and grapheme and word movement. It is the text model of the UI text widgets and the example editor. Usage is in the module's doc comment.

## Offsets and returned text

- Offsets are bytes. Keep cursors on boundaries by moving with the grapheme functions.
- `line_text` and `text_range` results are invalid after the next edit.

## Undo

Each edit is recorded as `(offset, removed, inserted, group)`. Adjacent typing or deletion merges into one undo step.

- `begin_group` and `end_group` make several edits one step.
- `seal_undo` stops merging. Call it when the cursor moves.

## Grapheme and word movement

Grapheme helpers are re-exported from [Unicode_Text](unicode-text.md) and follow its extended cluster rules. Their second result reports invalid UTF-8 or limits. Reverse movement backs up to a guaranteed boundary, which preserves regional-indicator parity and long combining sequences.

Word movement goes by character class. Replacement decoding for rendering is in `graphemes.jai`.

## Storage layout

- Loaded text lives in `original`, which is never modified. Typing goes into `added`, which is append only.
- `pieces` are ordered `{from_added, start, length}` runs. An edit splits at most two.
- `line_starts` is a sorted offset array, so `line_of_offset` is a binary search.

## Changing it

- The piece table is in `module.jai` and undo is in `history.jai`.
- New merge rule: edit `merge_into` in `history.jai`, and keep `mergeable` in step.
- Tests: `jacket test --path stdlib/Extensions/Text_Buffer`.
