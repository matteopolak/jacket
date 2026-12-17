# Changing TOML

Notes for changing the code behind [TOML](../../../extensions/toml.md).

- `module.jai` holds the public model. `reader.jai` holds the declaration state and grammar. `scalar.jai` holds UTF-8, strings, numbers and dates. `writer.jai` holds output. `index.jai` holds lookup and insertion.
- The parser tracks how each table was introduced (implicit parent, header, dotted key, closed inline table or array of tables) to apply the duplicate and redefinition rules. Keep that declaration state separate from the semantic model.
- Add a regression before changing what is accepted, especially for cross-notation duplicates, date precision, failure cleanup and spans.
- Typed decoding restates the declaration rules in `toml_enter` (`decode.jai`). Change it together with `toml_parent` and `toml_header` in `reader.jai`.
