// A response closed by its owner while the client is evicting it (`max_open_responses`) is released once.
// test: skip_on(.WASM, reason = "needs Io fibers")
#import "Basic";
Http :: #import "Extensions/Http";
Io :: #import "Extensions/Io";

address: string;
connections: [..] *Connection;

// A connection whose close takes a while, as one that has something to say first does.
Connection :: struct {
    tcp: Io.Tcp_Stream;
    closes: int;
}

open :: (data: *void, url: Http.Url) -> Http.Link, Io.Io_Error {
    tcp, error := Io.connect(address);

    if error != .NONE return .{}, error;

    connection := New(Connection);
    connection.tcp = tcp;
    array_add(*connections, connection);

    link: Http.Link;

    link.reader.data = connection;
    link.reader.read_proc = (data: *void, buffer: [] u8) -> s64, Io.Io_Error {
        count, error := Io.read((cast(*Connection) data).tcp, buffer);

        return count, error;
    };

    link.reader.close_proc = (data: *void, now: bool) -> Io.Io_Error {
        connection := cast(*Connection) data;
        connection.closes += 1;

        if connection.closes > 1 return .CLOSED;
        if !now Io.sleep(50);

        return Io.close(connection.tcp, now);
    };

    link.writer = Io.writer_of(tcp);

    return link, .NONE;
}

// Sends the head and a start of a long body, then holds the connection.
serve :: (stream: Io.Tcp_Stream) {
    buffer: [4096] u8;

    Io.read(stream, buffer);
    Io.write(stream, "HTTP/1.1 200 OK\r\nContent-Length: 200000\r\n\r\nabc");
    Io.read(stream, buffer);
    Io.close(stream);
}

main :: () {
    Io.io_run(() {
        listener, error := Io.tcp_listen("127.0.0.1:0");

        assert(error == .NONE);

        local, _ := Io.local_address(listener);

        address = copy_string(Io.address_to_string(local));

        server := Io.spawn((listener: *Io.Tcp_Listener) {
            while true {
                stream, error := Io.accept(listener.*);

                if error != .NONE break;

                Io.spawn(serve, stream);
            }
        }, *listener);

        client: Http.Client;

        client.transport.open = open;
        client.max_open_responses = 1;

        first, first_error := Http.get(*client, "http://localhost/");

        assert(first_error.kind == .NONE, "%", Http.error_text(first_error));

        Second :: struct {
            client: *Http.Client;
            response: Http.Client_Response;
            done: bool;
        }

        second := Second.{ client = *client };

        // Its response evicts the first one, and closing that connection takes a while.
        Io.spawn((second: *Second) {
            error: Http.Client_Error;
            second.response, error = Http.get(second.client, "http://localhost/");
            assert(error.kind == .NONE, "%", Http.error_text(error));
            second.done = true;
        }, *second);

        while !connections[0].closes Io.sleep(1);

        Http.close(*first);

        while !second.done Io.sleep(1);

        assert(connections[0].closes == 1, "closed % times", connections[0].closes);

        buffer: [3] u8;
        count, read_error := Http.read_some(*second.response, buffer);

        assert(read_error.kind == .NONE && string.{ count, buffer.data } == "abc", "the second response: % %", count, Http.error_text(read_error));

        Http.close(*second.response);
        Io.cancel(server);
        Io.close(listener);
    });

    print("released once\n");
}

//= exit 0
//= stdout
//| released once
