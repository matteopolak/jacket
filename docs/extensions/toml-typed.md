# Typed TOML

`from_toml(T, text)` reads a TOML document straight into a struct while parsing it, and `to_toml(value)` writes one back, without building a document. It's the fast path for configuration files; use [`parse_toml`](toml.md) when the shape isn't known up front or you need spans and statement history.

```jai
#import "Basic";
#import "Hash_Table";
#import "Extensions/Toml";

Server :: struct {
    host: string;
    port: int; @Toml(default)
    tags: [..] string; @Toml(default)
}

Config :: struct {
    name: string;
    server: [] Server;
    limits: Table(string, int);
}

main :: () {
    text :: #string END
name = "api"
[[server]]
host = "a"
port = 80
[[server]]
host = "b"
tags = ["backup"]
[limits]
requests = 100
END

    config, error := from_toml(Config, text);
    assert(error.kind == .NONE);
    defer free_toml(*config);
    print("% % % %\n", config.name, config.server.count, config.server[1].tags, config.server[1].port);

    out, _ := to_toml(config.server[0]);
    print("%", out);
    free(out);

    _, bad := from_toml(Server, "host = 'a'\nport = 'eighty'\n");
    print("% %\n", bad.kind, toml_error_path(*bad));
}
```

```text
api 2 ["backup"] 0
host = "a"
port = 80
tags = []
TYPE $["port"]
```

## Supported types

Integers are range-checked and floats accept integers; `bool`, `string`, `Toml_Datetime`, structs, pointers (null when the key is absent) and `[..] T`, `[] T` and `[N] T` work, enums by name (or `as_number`), and unions don't. An array of tables goes into a `[..]`, `[]` or `[N]` of structs, a `[]` being grown in place so it must start empty and an `[N]` needing exactly `N` headers or an inline array of `N`.

`Table(string, V)` from `Hash_Table` takes a table, its keys coming from inline tables, dotted keys and `[a.key]` headers, with `V` anything listed here including structs, arrays of tables (`[[a.key]]`) and tables; keys are copied and freed with it. `as_number`, `range`, `message` and `rename_all` apply to every value, nested ones included, other options to the field, and the values' own struct notes still apply.

`Toml_Value` takes any value of any shape, such as `extra = { a = 1, b = [1, 'x'] }` or a table made of `[extra.sub]` and `[[extra.list]]` headers, as an untyped tree the target owns and nothing points into the input; `get` and `to_toml` work on it and `free_toml(*value)` releases it. `from_toml(Toml_Value, text)` and `from_toml(Table(string, V), text)` work for a whole document, `[..] Toml_Value` also takes `[[x]]` headers (written back as an inline array) and `*Toml_Value` reads all of the same, headers included, staying null when the key is absent.

## Field options

`@Toml(...)` follows a member (`port: int; @Toml(default)`) or a struct (`struct @Toml(default) {`). It is one [`Reflect`](reflect.md#the-note-format) note, as in `@Toml(default, range(1, 16))`.

| Option | Where | Effect |
| --- | --- | --- |
| `rename="key"`, `alias("key")` | field | key in the file; extra accepted keys |
| `rename_all="rule"` | struct, enum field | `lowercase`, `UPPERCASE`, `camelCase`, `PascalCase`, `snake_case`, `SCREAMING_SNAKE_CASE`, `kebab-case`, `SCREAMING-KEBAB-CASE`; enum names are `snake_case` otherwise |
| `default` | field, struct | not required, the declared initializer stays |
| `skip`, `skip_serializing`, `skip_deserializing` | field | ignored in both or one direction |
| `skip_serializing_if="empty"` (or `"zero"`, `"null"`) | field | omitted when true |
| `flatten` | struct field | its keys appear in the parent table |
| `range(lo, hi)` | integer field or table of integers | narrower bounds than the type |
| `message="..."` | field | static text for type and range errors |
| `as_number` | enum field | read and written as the integer |
| `unknown` | `[..] Toml_Unknown` field | collects ignored keys: dotted `path`, statement `start`/`end`, assignment `value` offset and `header` |
| `deny_unknown_fields` | struct | unknown keys are `.TYPE` errors (`Toml_Options.deny_unknown_fields` for every struct) |

## Errors and ownership

A field is required unless it is a pointer or it or its struct has `default`, a missing one being a `.TYPE` error whose path names it (`toml_error_path`, with array of tables elements such as `$["items"][1]["name"]`), type and range errors pointing at the value and duplicates at the second declaration. TOML's duplicate and table redefinition cases (`a = 1` then `a = 2`, `[a]` twice, `a.b = 1` then `[a]`, extending an inline table) are `.DUPLICATE` with the earlier one in `related`, and keys without a field are still validated against them before being ignored.

`from_toml` allocates strings, arrays and pointers from `context.allocator` and `free_toml(*value)` releases them and `Toml_Unknown.path`, leaving fields that still hold their declared default and `skip` or `skip_deserializing` ones, which decoding never fills. A failed decode frees what it allocated and returns a default value. `Toml_Options` (see [TOML](toml.md)) applies, plus `deny_unknown_fields`, and the module depends on `Basic`, `String` and `Compiler`.

## Encoding

Key and value lines come first, then `[table]` and `[[array of tables]]` headers for struct fields, as TOML requires, by dotted path. Structs in arrays of non-struct parents are inline tables, an empty array of tables is `key = []` so the key survives a round trip, null pointers are omitted and floats use the shortest round-trip spelling, a `float32` its own shortest (`0.1`). Writing counts the root, every value and array against `max_nodes` and every value's depth against `max_depth` as `to_toml` does, the root table at depth zero, each value one deeper than its container and an array of tables adding a level for the array and one for its elements.

## How decoding works

It reuses the document parser's reader, with the same string, number and date grammar, UTF-8 check, error spans and limits, reading a scalar into one scratch node and storing it at once. A `Toml_Frame` (`decode.jai`) replaces the document, with a record per table the input mentions and how each key was introduced (implicit parent, `[header]`, dotted key, assigned value or `[[array]]`), which is all the duplicate rules need. At compile time `generate.jai` writes three procedures per struct, which `module.jai` inserts: `toml_descend` dispatches and stores keys, `toml_finish` checks required ones once a table can no longer change and `toml_free_fields` frees. A `Table(string, V)` gets the same three with a record per key, entered when first declared; `Toml_Value` reads assigned values with the document parser into a scratch document and copies the result out; and frames with more than eight unknown keys add a hash index, so wide tables stay linear.
