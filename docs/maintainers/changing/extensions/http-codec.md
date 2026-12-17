# Changing Http codec

Notes for changing the code behind [Http codec](../../../extensions/http-codec.md).

- New strictness rule: put per-header rules in `note_header` (`parser.jai`) and whole-head rules in `finish_head`. Add the `Parse_Error_Kind` and status in `types.jai` and a case in `tests/smuggling.jai`.
- New well-known header: add it to `Header_Name` and `HEADER_NAMES` in the same order. Raise `HEADER_TABLE_SIZE` if the hash table crowds.
- New scan: write the vector loop in `scan.jai` with a scalar twin. `tests/codec.jai` compares both.
- Chunk framing is a byte-at-a-time state machine in `chunked.jai`.
- The llhttp fixtures are fetched, not committed: `PYTHONPATH=tools python3 tools/http_conformance/fetch.py` writes `target/llhttp-conformance/cases.jai`, and `jacket test` runs it first. Deliberate differences from them live in `tools/http_conformance/deviations.json`, each with a reason.
- Tests are `llhttp.jai`, `smuggling.jai`, `chunking.jai` and `codec.jai` in `stdlib/Extensions/Http/tests/`. `PYTHONPATH=tools python3 tools/stdlib/http_conformance.py` runs them with the `jacket` beside `--jaic` (`--jacket` names another; `PATH` is not searched). It fails when `--garden DIR` is given but Docker or the checkout is missing. `http-conformance.yml` runs it when the module changes.
