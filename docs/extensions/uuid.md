# UUID

`Extensions/Uuid` has 16-byte UUIDs: strict parsing and formatting, comparison, and generation of versions 3, 4, 5 and 7 from [RFC 9562](https://www.rfc-editor.org/rfc/rfc9562.html). Versions 1, 6 and 8 aren't generated, though any version parses.

```jai
#import "Basic";
#import "Extensions/Uuid";

main :: () {
    id, error := parse_uuid("{919108F7-52D1-4320-9BAC-F847DB4148A8}");
    text := format_uuid(id);
    print("% version %\n", text, uuid_version(id));

    dns, _ := parse_uuid("6ba7b810-9dad-11d1-80b4-00c04fd430c8");
    named := uuid_v5(dns, "example.com");
    print("%\n", format_uuid(named));

    first, _a := uuid_v7();
    second, _b := uuid_v7();
    print("%\n", uuid_compare(first, second));
}
```

```text
919108f7-52d1-4320-9bac-f847db4148a8 version 4
cfbff0d1-9375-5685-968c-48ce8b15ae17
-1
```

## Parsing and formatting

`parse_uuid(text)` returns `(Uuid, Uuid_Error)`. It accepts exactly the 8-4-4-4-12 hexadecimal form in either case, optionally with a lowercase `urn:uuid:` prefix or one pair of braces, and rejects whitespace, the form without hyphens and both wrappers at once. Input is capped at 45 bytes and never copied, and the version and variant are preserved whether or not this module generates them. `format_uuid` allocates the 36 characters, with an optional allocator, and `append_uuid(*builder, id)` writes into a `String_Builder` instead. A `Uuid` owns no memory, and `UUID_NIL` and `UUID_MAX` are the all-zero and all-one values.

An error has a kind, a static message and a byte offset, none of which needs freeing. The offset points at the offending byte for a syntax error, at the end of the input (capped at 45) for a length error and at the limit for a name that's too long, and is zero for generation errors.

## Generating

`uuid_v4()` uses the system's secure random source, and `uuid_v7()` combines Unix milliseconds, a 12-bit counter and 62 random bits so that IDs sort by creation time. Both return `(Uuid, Uuid_Error)`, giving `.RANDOM` and nil if randomness fails. They need `getentropy` on Unix or `BCryptGenRandom` on Windows.

`uuid_v3(namespace, name)` and `uuid_v5(namespace, name)` hash the namespace's bytes and then the name's, so equal inputs give equal IDs. Names are exact bytes, not normalized text. Version 3 is MD5 and version 5 SHA-1, for compatibility, and neither protects anything.

Version 7 follows the RFC's method 1, with the timestamp and counter in one atomic word shared by all threads. A new millisecond starts the counter at a random value from 1 to 1024 and later calls increment it. A clock that steps backwards keeps the previous timestamp and keeps counting. At 4095 further calls return `.EXHAUSTED` until the clock passes that timestamp, without waiting or wrapping, and a clock outside the 48-bit millisecond range returns `.CLOCK`. Successful calls are ordered by their atomic update, though threads may see them complete in another order, and the state lasts for the process only.

`uuid_variant` returns `.NCS`, `.RFC`, `.MICROSOFT` or `.FUTURE`, and `uuid_compare(a, b)` returns -1, 0 or 1 in network byte order, which also orders the text forms.

## Maps and JSON

`uuid_hash` and `uuid_equal` make a UUID a key for [`Hash_Map`](hash-map.md), and aliasing the module's two JSON procedures in a struct encodes a field as the canonical string and decodes any form `parse_uuid` takes, a bad one being Json's `.INVALID_VALUE`. Json's options bound the input around it.

```jai
#import "Basic";
#import "Extensions/Json";
Map :: #import "Extensions/Hash_Map";
U :: #import "Extensions/Uuid";

Item :: struct {
    id: U.Uuid; @Json(with="uuid_json")
    uuid_json_encode :: U.uuid_json_encode;
    uuid_json_decode :: U.uuid_json_decode;
}

main :: () {
    item: Item;
    item.id = U.parse_uuid("919108f7-52d1-4320-9bac-f847db4148a8");

    print("%\n", to_json(item));

    counts: Map.Map(U.Uuid, int, U.uuid_hash, U.uuid_equal);
    defer Map.free(*counts);
    Map.insert(*counts, item.id, 7);
    print("%\n", Map.get(*counts, item.id));
}
```

```text
{"id":"919108f7-52d1-4320-9bac-f847db4148a8"}
7
```
