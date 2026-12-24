// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Host name matching, checked against answers worked out in Python from RFC 9525 section 6 (RFC 6125
// before it) by tools/conformance/stdlib/tls.py: every certificate there is signed by the test CA
// and carries the key of fixtures/server.pem, so a client that trusts that CA accepts the chain and
// only the name decides. `jacket test` makes the table before it builds this file.
#import "Extensions/Testing";
#load "support/suite.jai";
Env_Output :: #import "Extensions/System";
Env_Output_File :: #import "File";

Name_Certificate :: struct {
    id: string;
    pem: string;
    // What the certificate was made with: its dNSName entries, its iPAddress entries (raw bytes)
    // and its common name.
    dns: [] string;
    addresses: [][] u8;
    common_name: string;
}

Name_Case :: struct {
    certificate: int;
    host: string;
    matches: bool;
}

#insert #run,host Env_Output_File.read_entire_file(Env_Output.output_path("tls-conformance/expected.jai"));

Verdict :: struct {
    kind: Tls.Tls_Error_Kind;
    flags: u32;
}

verdicts: [NAME_CASES.count] Verdict;

run_cases :: () {
    client_config := make_config("", "ca", max = .TLS_1_3);

    init(*client_config);

    last := -1;
    server_config: Tls.Tls_Config;

    for NAME_CASES {
        if it.certificate != last {
            if last >= 0 Tls.tls_config_free(*server_config);

            server_config = .{};
            server_config.certificate_chain_pem = NAME_CERTIFICATES[it.certificate].pem;
            server_config.private_key_pem = load("server.key");

            init(*server_config);

            last = it.certificate;
        }

        pair := connect_pair(*server_config, *client_config, it.host);

        verdicts[it_index] = .{ pair.client.error.kind, pair.client.error.verify_flags };

        close_pair(*pair);
    }

    Tls.tls_config_free(*server_config);
    Tls.tls_config_free(*client_config);
}

// RFC 9525 section 6.3 (DNS names, wildcards, case) and 6.4 (IP addresses; the common name is not
// used): the answer for every host name against every certificate.
host_names_follow_rfc_9525 :: () {
    Io.io_run(run_cases);

    wrong := 0;

    for NAME_CASES {
        accepted := verdicts[it_index].kind == .NONE;

        if accepted != it.matches {
            wrong += 1;

            log_error("% against % (%): %, expected %", it.host, NAME_CERTIFICATES[it.certificate].id, it_index, verdicts[it_index].kind, ifx it.matches then "a match" else "no match");
        }

        // A name that does not match is a VERIFY failure, not some other one.
        if !it.matches expect(verdicts[it_index].kind == .VERIFY, tprint("% against %: kind %", it.host, NAME_CERTIFICATES[it.certificate].id, verdicts[it_index].kind));
    }

    expect_equal(wrong, 0);
} @test

// The names a certificate lists, in the order it lists them, against the ones the generator put in.
certificate_names_lists_what_a_certificate_has :: () {
    for cert: NAME_CERTIFICATES {
        der := pem_der(cert.pem,, temp);
        names: Tls.Certificate_Names;

        require(Tls.certificate_names(.{ der.count, der.data }, *names), cert.id);

        expect_equal(names.dns.count, cert.dns.count, cert.id);

        for 0..min(names.dns.count, cert.dns.count) - 1 expect_equal(names.dns[it], cert.dns[it], tprint("%: dns %", cert.id, it));

        require_equal(names.addresses.count, cert.addresses.count);

        for address, k: cert.addresses {
            expect_equal(names.addresses[k].count, address.count, cert.id);
            expect(names.addresses[k] == string.{ address.count, address.data }, tprint("%: address %", cert.id, k));
        }

        expect(names.has_common_name && names.common_name == cert.common_name && !names.common_name_unreadable, tprint("%: common name '%'", cert.id, names.common_name));

        Tls.free_certificate_names(*names);
    }
} @test
