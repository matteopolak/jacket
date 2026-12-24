// test: skip_on(.WASM, reason = "needs the Http client, which runs on the Io scheduler")
// What the client does with URLs, redirects and servers that our own server never plays, using a
// hand-written HTTP/1.1 server that keeps the head of every request it gets. Run from this
// directory.
#load "support/server_support.jai";
#import "String";

// The heads the server received, in the order they came.
heads: [..] string;
base: string;

reply_to :: (target: string) -> string {
    if target == "/redirect-query" return "HTTP/1.1 302 Found\r\nContent-Length: 0\r\nLocation: /target?next=http://app/home\r\n\r\n";
    if target == "/dir/page?page=1" return "HTTP/1.1 302 Found\r\nContent-Length: 0\r\nLocation: ?page=2\r\n\r\n";

    return tprint("HTTP/1.1 200 OK\r\nContent-Length: %\r\n\r\n%", target.count, target);
}

// Answers the requests of one connection until the client closes it.
serve_connection :: (stream: Io.Tcp_Stream) {
    defer Io.close(stream);

    seen: [..] u8;
    buffer: [4096] u8;

    while true {
        end := find_index_from_left(string.{ seen.count, seen.data }, "\r\n\r\n");

        if end < 0 {
            count, error := Io.read(stream, buffer);

            if error != .NONE || count == 0 return;

            for 0..count - 1 array_add(*seen, buffer[it]);

            continue;
        }

        head := copy_string(string.{ end, seen.data });

        array_add(*heads, head);

        for 0..seen.count - end - 5 seen[it] = seen[it + end + 4];

        seen.count -= end + 4;

        _, _, after := split_from_left(head, " ");
        _, target := split_from_left(after, " ");

        Io.write(stream, reply_to(target));
    }
}

accept_connections :: (listener: Io.Tcp_Listener) {
    while true {
        stream, error := Io.accept(listener);

        if error != .NONE break;

        Io.spawn(serve_connection, stream);
    }
}

// The body of the answer to `request`, or the error's text.
answer :: (client: *Client, request: Client_Request) -> string {
    response, error := send(client, request);

    defer close(*response);

    if error.kind != .NONE return tprint("%: %", error.kind, error_text(error));

    text, read_error := read_text(*response);

    if read_error.kind != .NONE return tprint("%: %", read_error.kind, error_text(read_error));

    defer free(text);

    return copy_string(text,, temp);
}

// A `://` further into a relative URL or a `Location`, as in a query, does not make it absolute.
relative_with_url_in_query :: (api: *Client) {
    text := answer(api, .{ url = "/search?u=http://x" });

    check(text == "/search?u=http://x", "a relative URL with a URL in its query: %", text);

    text = answer(api, .{ url = "search?u=http://x" });
    check(text == "/search?u=http://x", "without the leading slash: %", text);

    text = answer(api, .{ url = "/redirect-query" });
    check(text == "/target?next=http://app/home", "a Location with a URL in its query: %", text);
}

// A `Location` that is only a query keeps the whole path.
query_only_location :: (api: *Client) {
    text := answer(api, .{ url = "/dir/page?page=1" });

    check(text == "/dir/page?page=2", "a Location of just a query: %", text);
}

main :: () {
    if !supported() return;

    Io.io_run(() {
        listener, error := Io.tcp_listen("127.0.0.1:0");

        check(error == .NONE, "listen");

        address, _ := Io.local_address(listener);

        base = copy_string(tprint("http://%", Io.address_to_string(address)));

        Io.spawn(accept_connections, listener);

        api: Client;

        api.base_url = base;
        api.timeout = 5000;

        relative_with_url_in_query(*api);
        query_only_location(*api);

        close_idle_connections();
        Io.close(listener);
    });

    finish();
}

//= exit 0
