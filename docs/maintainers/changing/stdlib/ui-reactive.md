# Changing Reactive UI

Notes for changing the code behind [Reactive UI](../../../stdlib/ui-reactive.md).

## Tests

New tests in `stdlib/Extensions/UI/tests/`:

- `reactive.jai`: signals, memos, effects, scopes, flush rounds, equality cutoff, cycles and leaks, without a window.
- `updates.jai`: a counter app updates one text node; a list update lays out only the changed rows; a frame with no change does no work, also in a list of 1 000 rows; one row's text changing touches the same nodes in lists of 10, 1 000 and 5 000 rows; one row's change costs the same in nodes visited, measured, arranged, painted and commands written in lists of 100, 1 000 and 10 000 rows; building a row takes at most 24 blocks and asks the heap for almost nothing; a memo shared by two labels computes once; removing widgets frees them; `each` without a key; a tab's contents are built when it is first shown.
- `virtual.jai`: only the rows in view exist; the extent is the whole list; scrolling builds the rows that arrive and disposes the ones that leave; one page of scrolling and one changed row touch the same nodes in lists of 100, 10k and 100k rows; rows keep their nodes when the list changes around them; focus and selection follow a key out of view and back; `scroll_to`; rows of measured heights settle to the exact extent; resizing builds the rows the new size shows; an idle list does no work; freeing the UI frees the list.
- `text-cache.jai`: a row looks each glyph up at most once; a thousand rows with the same text share one run; text seen before is not looked up again; a new scale shapes again; the cache stays within its bound.

Every other test, and the examples, move to the new API.
