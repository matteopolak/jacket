# Changing Text

Notes for changing the code behind [Text](../../../extensions/text.md).

## Making a change

- New byte search: add an `#insert #run dispatch(...)` line in `#scope_module` using `forward_search` or `backward_search`, then a one-line public procedure.
- Keep vector loops `no_inline`. Inlined into a big caller, LLVM can degrade them to byte loads.
- The rarity table only needs a rough order (`make_rarity`). The Two-Way switch happens when `misses * 32 > scanned`.
- `tests/variants.jai` and `tests/search.jai` compare against naive loops. Run `PYTHONPATH=tools python3 tools/stdlib/stdlib_runtime.py --filter Byte_Search`.
- Run benchmarks with `jacket bench --path benchmarks/stdlib`. Cases live in `benches/`: setup goes before the `for b` loop, and inputs and results use `black_box`.

## Tests against published data

`tests/utf8-conformance.jai` runs every sequence of Markus Kuhn's UTF-8 decoder stress test through `is_valid`, `decode` and `Unicode.utf8_next_character`. `is_valid` and `decode` must accept exactly the strictly valid ones. `utf8_next_character` must give one U+FFFD per maximal subpart of an invalid sequence, the count the Unicode Standard recommends and the WHATWG Encoding Standard requires; the expected code points come from Python's UTF-8 decoder. The test file is committed unchanged in `tests/fixtures/utf8/` with its CC BY 4.0 license text. `tools/conformance/utf8/fetch.py` checks it against the pinned digest and writes the cases, and `jacket test` runs it when the cases are missing. Nothing is downloaded.
