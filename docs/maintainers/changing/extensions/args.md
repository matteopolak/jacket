# Changing Args

Notes for changing the code behind [Args](../../../extensions/args.md).

- New note: read it in `read_field`, validate it in `analyze`, emit it in `generate_command`, and show it in `generate_description` and `render.jai`. Add a negative fixture `tests/corpus/negative/args-*.jai` (with a manifest entry) and a case in `tests/parse.jai`.
- New field type: add it to `classify_scalar`, then `store_value` in `runtime.jai`.
- After an intended help change, regenerate the goldens: `jaic stdlib/Extensions/Args/tests/fixtures/bless.jai -interp > stdlib/Extensions/Args/tests/fixtures/golden.jai`.
- Generated code cannot use `%` inside a `print` format.
- Unquoted generator names become identifiers, and notes are whitespace-delimited and never quoted.
