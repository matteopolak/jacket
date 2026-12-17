# Changing Http codec

Notes for changing the code behind [Http codec](../../../extensions/http-codec.md).

- New strictness rule: put per-header rules in `note_header` (`parser.jai`) and whole-head rules in `finish_head`. Add the `Parse_Error_Kind` and status in `types.jai` and a case in `tests/smuggling.jai`.
- New well-known header: add it to `Header_Name` and `HEADER_NAMES` in the same order. Raise `HEADER_TABLE_SIZE` if the hash table crowds.
- New scan: write the vector loop in `scan.jai` with a scalar twin. `tests/codec.jai` compares both.
- Chunk framing is a byte-at-a-time state machine in `chunked.jai`.
- Deliberate differences from the vendored llhttp fixtures live in `tools/corpus/http_deviations.json`, each with a reason. After editing it, run `PYTHONPATH=tools python3 tools/corpus/gen_http_corpus.py` and commit `tests/fixtures/llhttp_cases.jai`.
- Tests are `llhttp.jai`, `smuggling.jai`, `chunking.jai` and `codec.jai` in `stdlib/Extensions/Http/tests/`. `PYTHONPATH=tools python3 tools/stdlib/http_conformance.py` runs them with the `jacket` beside `--jaic` (`--jacket` names another; `PATH` is not searched). It fails when `--garden DIR` is given but Docker or the checkout is missing. `http-conformance.yml` runs it when the module changes.
