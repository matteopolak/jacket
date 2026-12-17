# Changing Unicode text

Notes for changing the code behind [Unicode text](../../../extensions/unicode-text.md).

Keep rule changes in `segmentation.jai` and normalization in `module.jai`.

Generated files use deduplicated 256-code-point blocks, a first-stage block index and a second-stage payload, with composition pairs sorted for binary search. The shared Regex generator's `open_source` owns UCD URL and SHA-256 pinning; do not add another downloader.

Regenerate the tables and fetch the conformance suites (written to `target/unicode-text-conformance/`), then test:

```sh
export PYTHONPATH=tools
python3 tools/generators/gen_unicode_text.py --formatter target/jaifmt
python3 tools/unicode_text_conformance/fetch.py   # also part of tools/portable/build_portable.py data
jacket test --path stdlib/Extensions/Unicode_Text
```

Missing suites fail the conformance tests with the command to run. The tests check every row of all four suites, the width of every code point, the normalization-form invariants, quick-check answers, and unchanged scalars omitted from normalization Part 1 (surrogates excepted, since they are not valid UTF-8). Safety tests cover malformed input, limits, long sequences, stream-safe idempotence and allocation balance.

`jacket bench --path stdlib/Extensions/Unicode_Text` runs separate NFC and grapheme cases over the generated mixed-script corpus. `bench/reference.py` uses Python's `unicodedata` on the same corpus. Run measurements after builds finish.
