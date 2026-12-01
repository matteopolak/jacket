# Typed TOML

`from_toml(T, text)` reads a TOML document straight into a struct, and `to_toml(value)` writes one back. No document is built. Values land in the target as they are parsed.

It is the fast path for configuration files. Use [`parse_toml`](toml.md) when the shape is not known up front or you need spans and statement history.

```jai
Server :: struct {
    host: string;
    port: int; @toml(default)
    tags: [..] string; @toml(default)
}

server, error := from_toml(Server, "host = 'a'\nport = 80\n");
assert(error.kind == .NONE && server.port == 80);
text, _ := to_toml(server);   // host = "a"\nport = 80\ntags = []\n
free(text);
free_toml_value(*server);
```

## Supported types

- Integers, range-checked.
- Floats. Integers are accepted.
- `bool` and `string`.
- Enums, by name. Use `as_number` for numbers.
- `Toml_Datetime`.
- Structs.
- Pointers. Absent keys stay null.
- `[..] T`, `[] T` and `[N] T`.

Unions are not supported.

Arrays of tables (`[[x]]`) go into a `[..]`, `[]` or `[N]` of structs. A `[]` view is grown in place, so it must start empty. A `[N]` needs exactly `N` headers, or an inline array of `N` elements.

### Tables as maps

`Table(string, V)` (the `Hash_Table`) takes a table. Its keys come from inline tables, dotted keys and `[a.key]` headers. `V` is anything else on this list, including structs, arrays of tables (`[[a.key]]`) and other tables. Keys are copied and freed with the table.

The value options `as_number`, `range=`, `message=` and `rename_all=` on the field apply to every value, including the values of nested tables. The other options apply to the field. The values' own struct notes still apply.

### Untyped values

`Toml_Value` takes any value as the document parser would build it, whatever shape the data has: `extra = { a = 1, b = [1, 'x'] }`, or a table made of `[extra.sub]` and `[[extra.list]]` headers.

It is an untyped tree that the target owns. Nothing points into the input. `toml_get`, `toml_get_path` and `write_toml` work on it, and `free_toml_value` releases it.

- `from_toml(Toml_Value, text)` and `from_toml(Table(string, V), text)` also work as a whole document.
- `[..] Toml_Value` also takes `[[x]]` headers, each element a table. The encoder writes it as an inline array.
- `*Toml_Value` reads inline values only.

## Field options

`@toml(...)` follows the member (`port: int; @toml(default)`) or the struct (`struct @toml(default) {`).

| Option | Where | Effect |
| --- | --- | --- |
| `rename=key`, `alias=key` | field | Key in the file; extra accepted keys |
| `rename_all=rule` | struct, enum field | `lowercase`, `UPPERCASE`, `camelCase`, `PascalCase`, `snake_case`, `SCREAMING_SNAKE_CASE`, `kebab-case`, `SCREAMING-KEBAB-CASE`. Enum names are `snake_case` unless a rule says otherwise |
| `default` | field, struct | Not required; the declared initializer stays |
| `skip`, `skip_serializing`, `skip_deserializing` | field | Ignore in both or one direction |
| `skip_serializing_if=empty\|zero\|null` | field | Omit when true |
| `flatten` | struct field | The field's keys appear in the parent table |
| `range=lo..hi` | integer field, or a table of integers | Narrower bounds than the type |
| `message="..."` | field | Static text for the field's type and range errors; `~` stands for a space, since a note ends at the first one |
| `as_number` | enum field | Read and write the integer value |
| `unknown` | `[..] Toml_Unknown` field | Collects ignored keys: dotted `path`, the statement `start`/`end`, the assignment's `value` offset and `header` |
| `deny_unknown_fields` | struct | Unknown keys are `.TYPE` errors; `Toml_Options.deny_unknown_fields` does it for every struct |

## Errors

A field is required unless it has `default`, or its struct does. A missing key is a `.TYPE` error whose path names it.

Error paths include the element of an array of tables: `$["items"][1]["name"]`. Type and range errors point at the value. Duplicates point at the second declaration.

Decoding rejects TOML's duplicate-key and table-redefinition cases as `.DUPLICATE`, with the earlier declaration in `related`. Examples are `a = 1` then `a = 2`, `[a]` twice, `a.b = 1` then `[a]`, or extending an inline table.

Keys the type has no field for are validated and ignored, so unknown data still obeys these rules. A field marked `@toml(unknown)` collects them.

## Ownership

`from_toml` allocates strings, arrays and pointers from `context.allocator`. `free_toml_value(*value)` releases them. It leaves fields that still hold their declared default alone. `Toml_Unknown.path` is owned too, and the same call frees it.

A failed decode frees everything it allocated and returns a default value.

## Options and dependencies

`Toml_Options` (see [TOML](toml.md)) applies, plus `deny_unknown_fields`. The module needs only `Basic`, `String` and `Compiler`.

## Encoding

Encoding writes key and value lines first, then `[table]` and `[[array of tables]]` headers for struct fields. TOML requires that order. It recurses with the dotted path.

- Structs inside arrays of non-struct parents are written as inline tables.
- An empty array of tables is written as `key = []`, so the key survives a round trip.
- Null pointers are omitted.
- Floats use the shortest round-trip spelling. A `float32` is written with its own shortest digits (`0.1`, not `0.10000000149011612`).

Writing counts the root, every value and every array against `max_nodes`. It counts the depth of every value against `max_depth`. The root table is depth zero, each value is one deeper than its table or array, and an array of tables adds a level for the array and one for its elements. This is exactly what `write_toml` does.

## How decoding works

Decoding reuses the document parser's reader: the same string, number and date grammar, UTF-8 check, error spans and `Toml_Options` limits. A scalar is read into one scratch node and stored at once.

`Toml_Frame` (`decode.jai`) replaces the document. It holds one record per table the input mentions, with how each key was introduced: implicit parent, `[header]`, dotted key, assigned value or `[[array]]`. Those records are all the duplicate-key and redefinition rules need.

At compile time, `generate.jai` writes three procedures per struct type, and `module.jai` inserts them:

- `toml_descend` dispatches keys and stores values.
- `toml_finish` checks required keys. It runs when a table can no longer change.
- `toml_free_fields` frees the fields.

A `Table(string, V)` gets the same three, with a frame record per key. The table gets an entry when its key is first declared. `toml_descend_value` in `decode.jai` handles a `Toml_Value`. It reads assigned values with the document parser into a scratch document and copies the result out.

Unknown keys are tracked by name in the frame. Frames with more than eight unknown keys add a hash index, so wide tables stay linear.

## Changing it

- A new option: parse it in `read_leaf` (`generate.jai`), then use it in `emit_read`, `generate_descend` or the encoders.
- A new field type: add a `toml_read_*` helper in `decode.jai`, and a case in `emit_read`, `emit_write` and `emit_free`. A type that is a table of its own, like `Table`, also needs a branch in `generate_descend`, `generate_finish` and the encoders. `emit_step` is the shared part that decides what a key does once it reached a place.
- The declaration rules live in `toml_enter`. The parser's `toml_parent` and `toml_header` in `reader.jai` state the same rules for the document, so change both together.
- Limits count what is read. `max_nodes` counts values and tables, `max_depth` counts nested arrays and inline tables, and `max_retained_bytes` counts the decoded strings. `tests/writer-depth.jai` compares the reader and writer at every limit.
- Tests are in `stdlib/Extensions/Toml/tests/typed.jai`, plus `typed-shapes.jai`, `typed-maps.jai`, `error-paths.jai`, `unknown-wide.jai` and `writer-limits.jai`. They also check that decoding, success or failure, leaves no allocation behind.
