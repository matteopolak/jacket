// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Connecting to a host over every address it has: the ordered list `resolve_all` gives, `connect_any` falling back
// from a refused address, its losers being closed, and `connect` reaching a listener that is only on IPv6 or only on
// IPv4 through `localhost`. Tests that need an IPv6 loopback say so and skip where the host has none.
#import "Basic";
Io :: #import "Extensions/Io";

skipped := 0;

skip :: (what: string, reason: string) {
    skipped += 1;
    print("skipped %: %\n", what, reason);
}

// Whether `localhost` has an address of `family` here.
localhost_has :: (family: Io.Address_Family) -> bool {
    addresses, error := Io.resolve_all("localhost", 1);
    if error != .NONE return false;

    for addresses if it.family == family return true;

    return false;
}

// A listener on `text`, or a failed one when this host cannot listen there.
listen_on :: (text: string) -> Io.Tcp_Listener, Io.Address, bool {
    listener, error := Io.tcp_listen(text);
    if error != .NONE return .{}, .{}, false;

    address, _ := Io.local_address(listener);

    return listener, address, true;
}

// A port nothing listens on: listened on and closed, with a connection still open so the kernel does not hand it out.
Refused :: struct {
    address: Io.Address;
    holder: Io.Tcp_Stream;
    other: Io.Tcp_Stream;
}

make_refused :: () -> Refused {
    refused: Refused;

    listener, address, ok := listen_on("127.0.0.1:0");

    assert(ok, "listen");

    refused.address = address;
    refused.holder, _ = Io.connect(address);
    refused.other, _ = Io.accept(listener);

    Io.close(listener);

    return refused;
}

drop_refused :: (refused: Refused) {
    Io.close(refused.holder);
    Io.close(refused.other);
}

test_resolve_all :: () {
    addresses, error := Io.resolve_all("127.0.0.1", 80);

    assert(error == .NONE && addresses.count == 1);
    assert(addresses[0].family == .IPV4 && addresses[0].port == 80 && addresses[0].bytes[0] == 127);

    addresses, error = Io.resolve_all("::1", 81);

    assert(error == .NONE && addresses.count == 1);
    assert(addresses[0].family == .IPV6 && addresses[0].port == 81 && addresses[0].bytes[15] == 1);

    long: [300] u8;
    for *long it.* = #char "a";

    _, error = Io.resolve_all(string.{ 300, long.data }, 80);

    assert(error == .INVALID, "a name too long to exist: %", error);

    addresses, error = Io.resolve_all("localhost", 4242);

    assert(error == .NONE && addresses.count >= 1 && addresses.count <= 16, "localhost: % %", error, addresses.count);

    for addresses assert(it.port == 4242 && it.family != .NONE, "an address of localhost: %", Io.address_to_string(it));

    // IPv6 and IPv4 addresses alternate until one family runs out.
    for 1..addresses.count - 1 {
        if addresses[it].family == addresses[it - 1].family {
            for other: it..addresses.count - 1 {
                assert(addresses[other].family == addresses[it].family, "families do not alternate: %", Io.address_to_string(addresses[other]));
            }

            break;
        }
    }

    // `resolve` is the first IPv4 address of that list, or its first address.
    one, _ := Io.resolve("localhost", 4242);
    expected := addresses[0];

    for addresses if it.family == .IPV4 {
        expected = it;

        break;
    }

    assert(Io.address_to_string(one) == Io.address_to_string(expected));
}

test_connect_any_falls_back :: () {
    refused := make_refused();

    defer drop_refused(refused);

    listener, good, ok := listen_on("127.0.0.1:0");

    assert(ok);
    defer Io.close(listener);

    client, error := Io.connect_any(.[refused.address, good]);

    assert(error == .NONE, "the second address should connect: %", error);

    server, accept_error := Io.accept(listener);

    assert(accept_error == .NONE);

    peer, _ := Io.peer_address(client);

    assert(peer.port == good.port);

    Io.close(client);
    Io.close(server);

    // Every address refusing gives the last error; no addresses is invalid.
    _, error = Io.connect_any(.[refused.address, refused.address]);

    assert(error == .CONNECTION_REFUSED, "all refused: %", error);

    _, error = Io.connect_any(.[]);

    assert(error == .INVALID, "no addresses: %", error);

    // A negative delay waits for each attempt to fail before the next.
    client, error = Io.connect_any(.[refused.address, good], -1);

    assert(error == .NONE, "sequential: %", error);

    Io.close(client);

    server, accept_error = Io.accept(listener);
    assert(accept_error == .NONE);
    Io.close(server);
}

// Starting every attempt at once leaves one connection. A connection the losing attempt made is closed: its listener
// takes it and reads the end of the stream at once.
test_connect_any_closes_losers :: () {
    listeners: [2] Io.Tcp_Listener;
    addresses: [2] Io.Address;

    for 0..1 {
        listener, address, ok := listen_on("127.0.0.1:0");
        assert(ok);

        listeners[it] = listener;
        addresses[it] = address;
    }

    for round: 1..40 {
        client, error := Io.connect_any(addresses, 0);

        assert(error == .NONE, "round %: %", round, error);

        peer, _ := Io.peer_address(client);
        winner := ifx peer.port == addresses[0].port then 0 else 1;

        assert(peer.port == addresses[winner].port);

        server, accept_error := Io.accept(listeners[winner]);

        assert(accept_error == .NONE, "the winner's listener: %", accept_error);
        Io.close(server);
        Io.close(client);

        // The other listener has a connection only if its attempt got that far.
        loser: Io.Tcp_Stream;
        got_loser := false;

        Io.with_deadline(20, #code {
            loser, accept_error = Io.accept(listeners[1 - winner]);
            got_loser = accept_error == .NONE;
        });

        if got_loser {
            buffer: [8] u8;
            count: s64;
            read_error: Io.Io_Error;

            Io.with_deadline(2000, #code {
                count, read_error = Io.read(loser, buffer);
            });

            assert(read_error != .TIMED_OUT, "round %: the losing connection was left open", round);
            Io.close(loser);
        }
    }

    for 0..1 Io.close(listeners[it]);
}

// `localhost` is tried address by address, so a listener on one family is found whichever comes first.
test_localhost_one_family :: () {
    if !localhost_has(.IPV6) {
        skip("localhost to a listener on ::1", "localhost has no IPv6 address here");
    } else {
        listener, address, ok := listen_on("[::1]:0");

        if !ok {
            skip("localhost to a listener on ::1", "no IPv6 loopback here");
        } else {
            client, error := Io.connect("localhost", address.port);

            assert(error == .NONE, "localhost to ::1: %", error);

            server, accept_error := Io.accept(listener);

            assert(accept_error == .NONE);

            peer, _ := Io.peer_address(client);

            assert(peer.family == .IPV6);

            Io.close(client);
            Io.close(server);
            Io.close(listener);
        }
    }

    if !localhost_has(.IPV4) {
        skip("localhost to a listener on 127.0.0.1", "localhost has no IPv4 address here");
    } else {
        listener, address, ok := listen_on("127.0.0.1:0");

        assert(ok);

        client, error := Io.connect("localhost", address.port);

        assert(error == .NONE, "localhost to 127.0.0.1: %", error);

        server, accept_error := Io.accept(listener);

        assert(accept_error == .NONE);

        peer, _ := Io.peer_address(client);

        assert(peer.family == .IPV4);

        Io.close(client);
        Io.close(server);
        Io.close(listener);
    }
}

test_connect_literals :: () {
    listener, address, ok := listen_on("[::1]:0");

    if !ok {
        skip("connect to [::1]", "no IPv6 loopback here");

        return;
    }

    client, error := Io.connect("::1", address.port);

    assert(error == .NONE, "connect to ::1: %", error);
    Io.close(client);

    text := tprint("[::1]:%", address.port);

    client, error = Io.connect(text);

    assert(error == .NONE, "connect to %: %", text, error);
    Io.close(client);

    server, _ := Io.accept(listener);

    Io.close(server);
    server, _ = Io.accept(listener);
    Io.close(server);
    Io.close(listener);
}

// A call that is canceled or runs past its deadline gives that error, and leaves its attempts closed.
test_connect_any_stops :: () {
    listener, good, ok := listen_on("127.0.0.1:0");

    assert(ok);
    defer Io.close(listener);

    error := Io.Io_Error.NONE;

    Io.with_deadline(0, #code {
        _, error = Io.connect_any(.[good, good]);
    });

    assert(error == .TIMED_OUT, "a passed deadline: %", error);

    Stopped :: struct {
        group: *Io.Wait_Group;
        error: *Io.Io_Error;
        address: Io.Address;
    }

    group: Io.Wait_Group;

    Io.add(*group);

    fiber := Io.spawn((stopped: Stopped) {
        defer Io.done(stopped.group);

        _, stopped.error.* = Io.connect_any(.[stopped.address, stopped.address]);
    }, Stopped.{ *group, *error, good });

    Io.cancel(fiber);
    Io.wait(*group);

    assert(error == .CANCELED, "a canceled call: %", error);

    // Nothing is left half-open: a normal connect still works, and the listener has only that one.
    client, connect_error := Io.connect_any(.[good, good]);

    assert(connect_error == .NONE, "after stopping: %", connect_error);
    Io.close(client);
}

main :: () {
    Io.io_run(() {
        test_resolve_all();
        test_connect_any_falls_back();
        test_connect_any_closes_losers();
        test_localhost_one_family();
        test_connect_literals();
        test_connect_any_stops();
    });

    print("ok (% skipped)\n", skipped);
}

//= exit 0
