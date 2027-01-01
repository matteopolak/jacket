// A failed from_json of a document with variants frees everything it allocated, wherever it fails,
// in every tagging form and in an untagged variant that tries several cases. A tracking allocator
// counts the blocks outstanding after decoding a valid document cut off at every byte and with
// every byte replaced in turn, in the scalar and the vector paths. free then releases the
// live cases of what decoded.
//
//     jaic stdlib/Extensions/Json/tests/variant-leaks.jai -interp

#import "Basic";
#import "String";
#import "Hash_Table";
#import "Extensions/Json";
#load "scan.inc";
#import "Extensions/Variant";

failures := 0;

check :: (condition: bool, what: string, loc := #caller_location) {
    if condition return;
    print("FAIL (line %): %\n", loc.line_number, what);
    failures += 1;
}

CT :: #import "Extensions/Testing";

Named :: struct {
    name: string;
    tags: [..] string;
}

Listed :: struct {
    items: [..] string;
    extra: string;
}

Empty :: struct {}

// Cases that own memory at every depth.
Payload :: Variant(struct {
    empty: Empty;
    named: Named;
    listed: Listed;
    text: string;
    list: [..] string;
});

Scalars :: Variant(s64, string, bool);

Plain :: struct {
    label: string;
    external: Payload;
    internal: Variant(Named, Listed); @Json(tag="kind")
    adjacent: Payload; @Json(tag="t", content="c")
    loose: Variant(Named, Listed); @Json(untagged)
    scalar: Scalars;
    many: [..] Payload;
    maybe: Json_Field(Payload);
    by_name: Table(string, Payload);
    last: string;
}

DOCUMENT :: "{ \"label\": \"a label with an escape \\n inside\", \"external\": {\"named\": {\"name\": \"external name\", \"tags\": [\"t1\", \"t2\"]}}, \"internal\": {\"kind\": \"listed\", \"items\": [\"i1\", \"i2\"], \"extra\": \"more\"}, \"adjacent\": {\"c\": {\"items\": [\"a1\", \"a2\"], \"extra\": \"x\"}, \"t\": \"listed\"}, \"loose\": {\"items\": [\"l1\"], \"extra\": \"loose text\"}, \"scalar\": \"a string scalar\", \"many\": [{\"text\": \"s1\"}, {\"empty\": {}}, {\"list\": [\"m1\", \"m2\"]}, {\"named\": {\"name\": \"n\", \"tags\": []}}], \"maybe\": {\"text\": \"maybe text\"}, \"by_name\": {\"k\": {\"listed\": {\"items\": [\"b1\"], \"extra\": \"e\"}}, \"k2\": {\"text\": \"again\"}, \"k\": {\"text\": \"replaced\"}}, \"last\": \"last text\" }";

Expectation :: enum {
    SUCCEEDS;
    FAILS;
    EITHER;
}

decode_and_release :: (text: string, label: string, expectation: Expectation) {
    tally: CT.Tally;
    succeeded: bool;
    kind: Json_Error_Kind;
    offset: int;
    default_result: bool;

    {
        push_allocator(CT.tally_proc, *tally);

        value, error := scanned(Plain, text);

        succeeded = error.kind == .NONE;
        kind = error.kind;
        offset = error.offset;

        if succeeded {
            free_json(*value);
        } else {
            default_result = value.label.count == 0 && value.many.count == 0 && value.external.which == .EMPTY && value.by_name.count == 0;
        }
    }

    if succeeded {
        check(expectation != .FAILS, tprint("% decoded", label));
    } else {
        check(expectation != .SUCCEEDS, tprint("% failed unexpectedly (%, offset %)", label, kind, offset));
        check(default_result, tprint("% returned a default value", label));
    }

    check(tally.outstanding == 0, tprint("% left % blocks allocated", label, tally.outstanding));
}

sweep :: () {
    text := DOCUMENT;

    decode_and_release(text, "the whole document", .SUCCEEDS);

    for length: 0..text.count - 1 {
        if !CT.sampled_cut(length, text.count) continue;

        decode_and_release(slice(text, 0, length), tprint("the first % bytes", length), .FAILS);
    }

    for offset: 0..text.count - 1 {
        copy := copy_string(text);

        copy[offset] = #char "@";
        decode_and_release(copy, tprint("byte % replaced", offset), .EITHER);
        free(copy);
    }

    decode_and_release(tprint("% x", text), "trailing data", .FAILS);
}

shapes :: () {
    // Wrong tags and shapes after the payload has been read.
    decode_and_release("{\"external\": {\"named\": {\"name\": \"n\"}, \"empty\": {}}}", "two keys", .FAILS);
    decode_and_release("{\"external\": {\"listed\": {\"items\": [\"a\"], \"extra\": 1}}}", "a bad field after strings", .FAILS);
    decode_and_release("{\"internal\": {\"items\": [\"a\", \"b\"], \"kind\": \"named\", \"name\": \"n\"}}", "a missing field at the end of a case", .FAILS);
    decode_and_release("{\"internal\": {\"items\": [\"a\"], \"extra\": \"x\", \"kind\": \"Unknown\"}}", "an unknown internal tag", .FAILS);
    decode_and_release("{\"adjacent\": {\"t\": \"named\", \"c\": {\"name\": \"n\", \"tags\": [\"a\"]}, \"c\": {\"name\": \"m\"}}}", "a repeated content", .FAILS);
    decode_and_release("{\"adjacent\": {\"c\": {\"name\": \"n\", \"tags\": [\"a\"]}, \"t\": \"Nowhere\"}}", "an unknown adjacent tag after the content", .FAILS);
    decode_and_release("{\"adjacent\": {\"t\": \"named\", \"c\": {\"name\": \"n\"}, \"other\": [1,", "an unfinished adjacent object", .FAILS);
    decode_and_release("{\"loose\": {\"name\": 5}}", "no untagged case fits", .FAILS);
    decode_and_release("{\"loose\": {\"items\": [\"a\", 2]}}", "an untagged case that fails after allocating", .FAILS);
    decode_and_release("{\"scalar\": []}", "no scalar fits", .FAILS);
    decode_and_release("{\"many\": [{\"text\": \"ok\"}, {\"text\": 3}]}", "a bad element after a good one", .FAILS);
    decode_and_release("{\"maybe\": {\"listed\": {\"items\": [\"a\"], \"extra\": []}}}", "a bad Json_Field payload", .FAILS);
    decode_and_release("{\"by_name\": {\"a\": {\"list\": [\"x\", 1]}}}", "a bad table payload", .FAILS);
}

// free on what decoded: the live case of each variant is released, the variant zeroed, and a
// second call does nothing.
releasing :: () {
    tally: CT.Tally;
    cleared: bool;

    {
        push_allocator(CT.tally_proc, *tally);

        value := scanned(Plain, DOCUMENT);

        free_json(*value);
        cleared = value.external.which == .EMPTY && value.internal.which == .NAMED && value.adjacent.which == .EMPTY && value.loose.which == .NAMED && value.scalar.which == .S64 && value.many.count == 0 && value.maybe.state == .MISSING;

        free_json(*value);
    }

    check(cleared, "free zeroes every variant");
    check(tally.outstanding == 0, tprint("free left % blocks allocated", tally.outstanding));
}

main :: () {
    releasing();

    for pass: 0..1 {
        test_scan = ifx pass == 1 then Json_Scan.INDEXED else Json_Scan.SCALAR;

        sweep();
        shapes();
    }

    assert(failures == 0);
    print("ok\n");
}

//= stdout
//| ok
//= stderr
