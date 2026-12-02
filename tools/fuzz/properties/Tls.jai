// One DER element: tag, length (short or long form) and content.
der_element :: (tag: u8, content: [] u8) -> [] u8 {
    out: [..] u8;
    out.allocator = temp;
    array_add(*out, tag);

    if content.count < 128 array_add(*out, cast(u8) content.count);
    else if content.count < 256 {
        array_add(*out, 0x81);
        array_add(*out, cast(u8) content.count);
    } else {
        array_add(*out, 0x82);
        array_add(*out, cast(u8) (content.count >> 8));
        array_add(*out, cast,trunc(u8) content.count);
    }

    array_add(*out, ..content);

    return out;
}

der_join :: (parts: ..[] u8) -> [] u8 {
    out: [..] u8;
    out.allocator = temp;
    for parts array_add(*out, ..it);

    return out;
}

// A certificate shaped like the real thing: a subject with a common name and a subject alternative name with a DNS and an IP entry.
der_certificate :: (dns: string, common_name: string) -> [] u8 {
    oid_cn := u8.[0x06, 0x03, 0x55, 0x04, 0x03];
    oid_san := u8.[0x06, 0x03, 0x55, 0x1D, 0x11];
    ip := u8.[10, 0, 0, 1];

    name := der_element(0x30, der_join(oid_cn, der_element(0x0C, cast([] u8) common_name)));
    subject := der_element(0x30, der_element(0x31, name));
    general := der_join(der_element(0x82, cast([] u8) dns), der_element(0x87, ip));
    san := der_element(0x30, der_join(oid_san, der_element(0x04, der_element(0x30, general))));
    extensions := der_element(0xA3, der_element(0x30, der_element(0x30, san)));

    empty := der_element(0x30, .[]);
    tbs := der_element(0x30, der_join(der_element(0xA0, u8.[0x02, 0x01, 0x02]), u8.[0x02, 0x01, 0x01], empty, empty, empty, subject, empty, extensions));

    return der_element(0x30, der_join(tbs, empty, u8.[0x03, 0x02, 0x00, 0x00]));
}

// Certificates with damaged bytes and lengths: the reader says no, or returns names that lie inside the input.
fuzz_tls_certificate_names :: (r: *Rng) {
    dns := ifx chance(r, 2) then "host.example" else gen(r, string);
    common := ifx chance(r, 2) then "cn.example" else gen(r, string);

    clean := der_certificate(dns, common);
    names: Target.Certificate_Names;

    ok := Target.certificate_names(clean, *names);

    assert(ok, "a well-formed certificate reads");
    assert(names.dns.count == 1 && names.dns[0] == dns, "the DNS name is read");
    assert(names.addresses.count == 1 && names.addresses[0].count == 4, "the IP address is read");
    Target.free_certificate_names(*names);

    damaged: [..] u8;
    damaged.allocator = temp;
    array_add(*damaged, ..clean);

    for 0..below(r, 4) {
        if damaged.count == 0 break;

        at := below(r, damaged.count);
        what := below(r, 4);

        if what == 0 damaged[at] ^= cast(u8) (1 << cast(u8) below(r, 8));
        else if what == 1 damaged[at] = gen(r, u8);
        else if what == 2 array_ordered_remove_by_index(*damaged, at);
        else damaged.count = at;
    }

    ok = Target.certificate_names(damaged, *names);

    if ok {
        low := cast(u64) damaged.data;
        high := low + cast(u64) damaged.count;

        for names.dns assert(it.count == 0 || (cast(u64) it.data >= low && cast(u64) it.data + cast(u64) it.count <= high), "a DNS name lies inside the input");
        for names.addresses assert(it.count == 0 || (cast(u64) it.data >= low && cast(u64) it.data + cast(u64) it.count <= high), "an address lies inside the input");
    }

    Target.free_certificate_names(*names);
}

// Arbitrary bytes are not certificates, and say so.
fuzz_tls_arbitrary_der :: (r: *Rng) {
    input := gen(r, string);
    names: Target.Certificate_Names;

    Target.certificate_names(.{ input.count, input.data }, *names);
    Target.free_certificate_names(*names);
}
