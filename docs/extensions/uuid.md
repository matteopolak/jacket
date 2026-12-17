# UUID

`#import "Extensions/Uuid"` provides 16-byte UUID values, strict text conversion, and v3, v4, v5 and v7 generation following [RFC 9562](https://www.rfc-editor.org/rfc/rfc9562.html). `UUID_NIL` and `UUID_MAX` are the all-zero and all-one sentinels. V1, v6 and v8 generation is outside this module.

## Parsing and formatting

`parse_uuid(text)` returns `(Uuid, Uuid_Error)`. It accepts exactly canonical 8-4-4-4-12 hexadecimal text in either hex case, optionally with a lowercase `urn:uuid:` prefix or in one pair of braces. It rejects whitespace, compact hex and combined wrappers. Input is capped at 45 bytes and never copied. Parsing preserves any version and variant, whether or not this module generates it.

```jai
id, error := parse_uuid("{919108F7-52D1-4320-9BAC-F847DB4148A8}");
text := format_uuid(id); // 919108f7-52d1-4320-9bac-f847db4148a8
free(text);
// Or append_uuid(*builder, id).
```

`Uuid` owns no memory. `format_uuid` allocates 36 bytes using its optional allocator (default `context.allocator`).

Errors contain a kind, a static message and a zero-based byte offset, and need no freeing. The offset is the offending byte for syntax errors, the input end (capped at 45) for length errors, the limit for name-limit errors, and zero for generation errors.

## Generating

`uuid_v4()` uses the system CSPRNG. `uuid_v7()` combines Unix milliseconds, a 12-bit counter and 62 fresh random bits. Both return `(Uuid, Uuid_Error)`. A randomness failure returns `.RANDOM` and nil. Generation needs an OS CSPRNG (`getentropy` on Unix, `BCryptGenRandom` on Windows); there is no seed or external service.

`uuid_v3(namespace, name)` and `uuid_v5(namespace, name)` hash the namespace bytes followed by the exact name bytes, then set the version and variant. Names are not normalized or interpreted as text. V3 uses MD5 and v5 uses SHA-1, for compatibility; neither is a security primitive.

### How v7 stays ordered

V7 uses RFC 9562 section 6.2 **method 1**. An atomic word holds the timestamp and counter, shared by all threads that import the module.

- On a newer millisecond, the counter starts at a random value from 1 through 1024. Later calls increment it.
- If the clock moves backward, the previous timestamp is held and the counter increments.
- At 4095, further calls return `.EXHAUSTED` until the clock passes that timestamp. There is no waiting and no counter wrap.
- A clock outside the unsigned 48-bit Unix millisecond range returns `.CLOCK`.
- Successful calls are ordered by their atomic state update; thread scheduling can change when callers observe completion.
- State lasts for the process and is not saved across restarts.

## Comparing and inspecting

`uuid_version` reads the raw version nibble. `uuid_variant` returns `.NCS`, `.RFC`, `.MICROSOFT` or `.FUTURE`. `uuid_compare(a, b)` returns -1, 0 or 1 in network-byte order, which also orders canonical strings. Equality compares all bytes.

## Maps and JSON

```jai
Map :: #import "Extensions/Hash_Map";
map: Map.Map(Uuid, int, uuid_hash, uuid_equal);
Map.insert(*map, UUID_NIL, 7);
Map.free(*map);
```

For JSON, alias Json's field handlers in the containing struct. Encoding always emits a canonical string. Decoding accepts the same forms as `parse_uuid` and reports invalid UUIDs as Json `.INVALID_VALUE`. Json's options bound the enclosing input.

```jai
U :: #import "Extensions/Uuid";
Item :: struct {
    id: U.Uuid; @json(with=uuid_json)
    uuid_json_encode :: U.uuid_json_encode;
    uuid_json_decode :: U.uuid_json_decode;
}
```

## Requirements

`Basic`, `String`, `Hash`, `Extensions/Json`, the internal SHA-1, `md5`, and the internal OS random source.

## Changing it

Text and layout logic, bounded name hashing and the atomic v7 state live in `module.jai`.

- Keep version and variant rewriting in one place.
- When changing monotonicity, preserve the atomic timestamp and counter pair.
- Extend `tests/uuid.jai`, which embeds the Appendix A and B vectors and checks rejection offsets, allocation balance, JSON and map integration.
- `tests/conformance.jai` reads the examples of RFC 9562 (every version of its appendices, the namespace IDs, and the integer form) and the `uuid` strings of the JSON Schema Test Suite from the RFC and suite files `tools/uuid_conformance/fetch.py` pins. `jacket test` runs it when the data is missing.

```sh
jacket test --path stdlib/Extensions/Uuid
jacket test --path stdlib/Extensions/Uuid --interp
jailint -D warnings stdlib/Extensions/Uuid/module.jai stdlib/Extensions/Uuid/tests/*.jai stdlib/Extensions/Uuid/benches/bench.jai
jacket bench --path stdlib/Extensions/Uuid
python3 stdlib/Extensions/Uuid/bench/reference.py
```

The reference benchmark needs Python with `uuid.uuid7` for its v7 comparison.
