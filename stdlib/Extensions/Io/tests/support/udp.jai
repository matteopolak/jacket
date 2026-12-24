// The UDP tests of suite.jai, over loopback, where a datagram is not lost at the volumes used here.

Udp_Pair :: struct {
    server: Io.Udp_Socket;
    client: Io.Udp_Socket;
    server_address: Io.Address;
    client_address: Io.Address;
}

udp_socket_on :: (text: string) -> Io.Udp_Socket, Io.Address {
    socket, error := Io.udp_bind(text);

    assert(error == .NONE, "udp_bind: %", error);

    address, address_error := Io.local_address(socket);

    assert(address_error == .NONE && address.port != 0, "local_address");

    return socket, address;
}

make_udp_pair :: () -> Udp_Pair {
    pair: Udp_Pair;
    pair.server, pair.server_address = udp_socket_on(LOOPBACK);
    pair.client, pair.client_address = udp_socket_on(LOOPBACK);

    return pair;
}

close_udp_pair :: (pair: Udp_Pair) {
    assert(Io.close(pair.server) == .NONE);
    assert(Io.close(pair.client) == .NONE);
}

test_udp_round_trip :: () {
    pair := make_udp_pair();

    defer close_udp_pair(pair);

    buffer: [9000] u8;

    assert(Io.send_to(pair.client, "ping", pair.server_address) == .NONE);

    count, from, error := Io.receive_from(pair.server, buffer);

    assert(error == .NONE && string.{ count, buffer.data } == "ping", "% %", count, error);
    assert(from.family == .IPV4 && from.port == pair.client_address.port);

    // An empty datagram arrives as one of no bytes.
    assert(Io.send_to(pair.server, "", from) == .NONE);

    count, from, error = Io.receive_from(pair.client, buffer);
    assert(error == .NONE && count == 0 && from.port == pair.server_address.port, "empty: % %", count, error);

    message: [8000] u8;
    for *message it.* = pattern(1, 2, it_index);

    assert(Io.send_to(pair.client, message, pair.server_address) == .NONE);

    count, from, error = Io.receive_from(pair.server, buffer);
    assert(error == .NONE && count == message.count, "large: % %", count, error);
    for 0..count - 1 assert(buffer[it] == message[it]);
}

test_udp_errors :: () {
    pair := make_udp_pair();

    defer close_udp_pair(pair);

    buffer: [16] u8;

    _, _, error := Io.receive_from(pair.server, .[]);

    assert(error == .INVALID, "empty buffer: %", error);

    _, error = Io.receive(pair.server, buffer);
    assert(error == .NOT_CONNECTED);
    assert(Io.send(pair.server, "x") == .NOT_CONNECTED);

    assert(Io.send_to(pair.client, "x", Io.Address.{}) == .INVALID);

    six, _ := Io.parse_address("[::1]:9");

    assert(Io.send_to(pair.client, "x", six) == .INVALID, "address family");

    huge := NewArray(70_000, u8);

    defer free(huge.data);
    too_large := Io.send_to(pair.client, huge, pair.server_address);

    assert(too_large == .INVALID, "too large: %", too_large);

    _, taken := Io.udp_bind(pair.server_address);

    assert(taken == .ADDRESS_IN_USE, "bind twice: %", taken);

    _, unparsed := Io.udp_connect("nonsense");

    assert(unparsed == .INVALID);
}

test_udp_truncation :: () {
    pair := make_udp_pair();

    defer close_udp_pair(pair);

    buffer: [4] u8;

    Io.send_to(pair.client, "abcd", pair.server_address);
    Io.send_to(pair.client, "efghi", pair.server_address);
    Io.send_to(pair.client, "a much longer datagram", pair.server_address);
    Io.send_to(pair.client, "next", pair.server_address);

    count, from, error := Io.receive_from(pair.server, buffer);

    assert(error == .NONE && string.{ count, buffer.data } == "abcd", "exact fit: %", error);

    expected := string.["efgh", "a mu"];

    for expected {
        count, from, error = Io.receive_from(pair.server, buffer);
        assert(error == .TRUNCATED && string.{ count, buffer.data } == it, "%: % %", it, count, error);
        assert(from.port == pair.client_address.port);
    }

    // The rest of a cut datagram is gone: the next one is whole.
    count, from, error = Io.receive_from(pair.server, buffer);
    assert(error == .NONE && string.{ count, buffer.data } == "next", "after: % %", count, error);

    // One that was cut while the receiver waited.
    Io.spawn((pair: Udp_Pair) {
        Io.send_to(pair.client, "waited for", pair.server_address);
    }, pair);

    count, from, error = Io.receive_from(pair.server, buffer);
    assert(error == .TRUNCATED && string.{ count, buffer.data } == "wait", "waiting: % %", count, error);
}

test_udp_connected :: () {
    pair := make_udp_pair();

    defer close_udp_pair(pair);

    client, error := Io.udp_connect(tprint("127.0.0.1:%", pair.server_address.port));

    assert(error == .NONE, "udp_connect: %", error);
    defer Io.close(client);

    buffer: [16] u8;

    assert(Io.send_to(client, "x", pair.server_address) == .INVALID);
    assert(Io.send(client, "hello") == .NONE);

    count, from, failure := Io.receive_from(pair.server, buffer);

    assert(failure == .NONE && count == 5);

    // Only the peer's datagrams arrive.
    address, _ := Io.local_address(client);

    assert(Io.send_to(pair.client, "stranger", address) == .NONE);
    assert(Io.send_to(pair.server, "peer", from) == .NONE);

    count, failure = Io.receive(client, buffer);
    assert(failure == .NONE && string.{ count, buffer.data } == "peer", "% %", count, failure);

    Io.send_to(pair.server, "too long for it", from);
    count, failure = Io.receive(client, buffer);
    assert(failure == .NONE && count == 15);
}

test_udp_closed_port :: () {
    gone, gone_address := udp_socket_on(LOOPBACK);

    assert(Io.close(gone) == .NONE);

    socket, _ := udp_socket_on(LOOPBACK);

    defer Io.close(socket);

    buffer: [16] u8;
    error: Io.Io_Error;

    // A socket with no single peer does not hear about it.
    assert(Io.send_to(socket, "anyone?", gone_address) == .NONE);

    Io.with_deadline(50, #code {
        _, _, error = Io.receive_from(socket, buffer);
    });
    assert(error == .TIMED_OUT, "unconnected: %", error);

    client, failure := Io.udp_connect(gone_address);

    assert(failure == .NONE);
    defer Io.close(client);

    assert(Io.send(client, "anyone?") == .NONE);

    Io.with_deadline(5000, #code {
        _, error = Io.receive(client, buffer);
    });
    assert(error == .CONNECTION_REFUSED, "connected: %", error);
}

UDP_CLIENTS :: 20;
UDP_ROUNDS :: 5;

Udp_Job :: struct {
    group: *Io.Wait_Group;
    server: Io.Address;
    index: int;
}

udp_echo :: (socket: Io.Udp_Socket) {
    buffer: [256] u8;

    while true {
        count, from, error := Io.receive_from(socket, buffer);
        if error != .NONE return;

        Io.send_to(socket, array_view(buffer, 0, count), from);
    }
}

udp_client :: (job: Udp_Job) {
    defer Io.done(job.group);

    socket, error := Io.udp_connect(job.server);

    assert(error == .NONE);
    defer Io.close(socket);

    message: [64] u8;
    reply: [64] u8;

    for round: 0..UDP_ROUNDS - 1 {
        for *message it.* = pattern(job.index, round, it_index);

        assert(Io.send(socket, message) == .NONE);

        count, failure := Io.receive(socket, reply);

        assert(failure == .NONE && count == message.count, "client %: % %", job.index, count, failure);
        for 0..count - 1 assert(reply[it] == message[it]);
    }
}

test_udp_many_fibers :: () {
    server, address := udp_socket_on(LOOPBACK);

    Io.spawn(udp_echo, server);

    group: Io.Wait_Group;

    for 0..UDP_CLIENTS - 1 {
        Io.add(*group);
        Io.spawn(udp_client, Udp_Job.{ *group, address, it });
    }

    assert(Io.wait(*group) == .NONE);
    assert(Io.close(server) == .NONE);
}

Udp_Waiter :: struct {
    socket: Io.Udp_Socket;
    results: *Io.Channel(Io.Io_Error);
}

udp_wait_once :: (waiter: Udp_Waiter) {
    buffer: [16] u8;
    _, _, error := Io.receive_from(waiter.socket, buffer);

    // `send` would refuse a canceled fiber.
    assert(Io.try_send(waiter.results, error));
}

// Several fibers waiting on one socket get one datagram each.
test_udp_shared_socket :: () {
    socket, address := udp_socket_on(LOOPBACK);

    defer Io.close(socket);

    results := Io.make_channel(Io.Io_Error, 3);

    defer Io.free(results);

    for 1..3 Io.spawn(udp_wait_once, Udp_Waiter.{ socket, results });

    Io.yield();

    for 1..3 assert(Io.send_to(socket, "one", address) == .NONE);

    for 1..3 {
        result, error := Io.recv(results);
        assert(error == .NONE && result == .NONE, "% %", error, result);
    }
}

test_udp_deadline_cancel_close :: () {
    socket, address := udp_socket_on(LOOPBACK);

    buffer: [16] u8;
    count: s64;
    error: Io.Io_Error;

    Io.with_deadline(20, #code {
        count, _, error = Io.receive_from(socket, buffer);
    });
    assert(error == .TIMED_OUT && count == 0, "deadline: %", error);

    Io.with_deadline(0, #code {
        error = Io.send_to(socket, "late", address);
    });
    assert(error == .TIMED_OUT, "expired deadline: %", error);

    // The socket still works, and the canceled receive took nothing.
    assert(Io.send_to(socket, "after", address) == .NONE);
    count, _, error = Io.receive_from(socket, buffer);
    assert(error == .NONE && string.{ count, buffer.data } == "after", "% %", count, error);

    results := Io.make_channel(Io.Io_Error, 2);

    defer Io.free(results);

    waiting := Io.spawn(udp_wait_once, Udp_Waiter.{ socket, results });

    Io.sleep(10);
    Io.cancel(waiting);

    result, _ := Io.recv(results);

    assert(result == .CANCELED, "cancel: %", result);

    for 1..2 Io.spawn(udp_wait_once, Udp_Waiter.{ socket, results });

    Io.sleep(10);
    assert(Io.close(socket) == .NONE);

    for 1..2 {
        result, _ = Io.recv(results);
        assert(result == .CLOSED, "close: %", result);
    }

    other, _ := udp_socket_on(LOOPBACK);

    assert(Io.close(other, now = true) == .NONE);
}

test_udp_ipv6 :: () {
    server, error := Io.udp_bind("[::1]:0");

    #if OS == .MACOS || OS == .IOS NO_FAMILY :: 47;
    else #if OS == .WINDOWS NO_FAMILY :: 10047;
    else NO_FAMILY :: 97;

    // A system without IPv6 cannot make the socket or has no loopback address.
    if error == .ADDRESS_UNAVAILABLE || (error == .OTHER && Io.last_platform_code() == NO_FAMILY) {
        print("skipped UDP over IPv6: the system has none\n");

        return;
    }

    assert(error == .NONE, "bind [::1]: %", error);
    defer Io.close(server);

    address, _ := Io.local_address(server);

    client, failure := Io.udp_connect(address);

    assert(failure == .NONE, "connect [::1]: %", failure);
    defer Io.close(client);

    assert(Io.send(client, "six") == .NONE);

    buffer: [16] u8;
    count, from, receive_error := Io.receive_from(server, buffer);

    assert(receive_error == .NONE && count == 3 && from.family == .IPV6 && from.bytes[15] == 1);

    assert(Io.send_to(server, "back", from) == .NONE);
    count, receive_error = Io.receive(client, buffer);
    assert(receive_error == .NONE && count == 4);
}

run_udp :: () {
    last_backend = Io.backend_name();

    test_udp_round_trip();
    test_udp_errors();
    test_udp_truncation();
    test_udp_connected();
    test_udp_closed_port();
    test_udp_many_fibers();
    test_udp_shared_socket();
    test_udp_deadline_cancel_close();
    test_udp_ipv6();
}
