// test: skip_on(.WASM, reason = "needs the Http server and router, which are not built for wasm")
// The client over IPv6 and over every address of a name: an IPv6 literal URL against a server on `[::1]`, and
// `localhost` against a server that listens on only one of `::1` and `127.0.0.1`. Checks that need an IPv6 loopback
// are skipped, with a message, on a host without one.
#load "support/server_support.jai";
#import "String";

api: Client;

hello :: () -> string {
    return "hello over the network";
}

// Whether this host has an IPv6 loopback to listen on.
has_ipv6_loopback :: () -> bool {
    ok := false;

    Io.io_run((out: *bool) {
        listener, error := Io.tcp_listen("[::1]:0");

        if error == .NONE {
            Io.close(listener);
            out.* = true;
        }
    }, *ok);

    return ok;
}

Family_Probe :: struct {
    family: Io.Address_Family;
    found: bool;
}

// Whether `localhost` has an address of `family`.
localhost_has :: (family: Io.Address_Family) -> bool {
    probe := Family_Probe.{ family = family };

    Io.io_run((probe: *Family_Probe) {
        addresses, error := Io.resolve_all("localhost", 80);
        if error != .NONE return;

        for addresses if it.family == probe.family probe.found = true;
    }, *probe);

    return probe.found;
}

// Gets `/hello` from `url` and checks the body.
expect_hello :: (url: string, what: string) {
    response, error := get(*api, url);

    defer close(*response);

    check(error.kind == .NONE, "% (%): %", what, url, error_text(error));
    if error.kind != .NONE return;

    text, text_error := read_text(*response);

    check(text_error.kind == .NONE && text == "hello over the network", "% body: %", what, text);
}

ipv6_literal :: (base: string, server: *Server) {
    check(server.address.family == .IPV6, "the server listens on IPv6: %", Io.address_to_string(server.address));
    check(begins_with(base, "http://[::1]:"), "the URL has an IPv6 literal: %", base);

    expect_hello(tprint("%/hello", base), "an IPv6 literal");
}

// `base` is `http://[::1]:PORT` or `http://127.0.0.1:PORT`: the same port through `localhost`.
through_localhost :: (base: string, server: *Server) {
    url := tprint("http://localhost:%/hello", server.address.port);

    expect_hello(url, "localhost");

    // Whether the pool or a fresh connection is used, the answer is the same on a second request.
    expect_hello(url, "localhost again");
}

main :: () {
    if !supported() return;

    get(*app, "/hello", hello);

    has_ipv6 := has_ipv6_loopback();

    if !has_ipv6 {
        print("skipped the IPv6 checks: no IPv6 loopback on this host\n");
    } else {
        run_server_on(*app, "[::1]:0", ipv6_literal);

        if localhost_has(.IPV6) {
            run_server_on(*app, "[::1]:0", through_localhost);
        } else {
            print("skipped localhost to ::1: localhost has no IPv6 address here\n");
        }
    }

    if localhost_has(.IPV4) {
        run_server_on(*app, "127.0.0.1:0", through_localhost);
    } else {
        print("skipped localhost to 127.0.0.1: localhost has no IPv4 address here\n");
    }

    finish();
}

app: App;

//= exit 0
