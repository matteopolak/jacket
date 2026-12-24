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

    if target == "/elsewhere" {
        other := replace(base, "127.0.0.1", "localhost",, temp);

        return tprint("HTTP/1.1 307 Temporary Redirect\r\nContent-Length: 0\r\nLocation: %/arrived\r\n\r\n", other);
    }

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

        if contains(head, " /too-large ") {
            Io.write(stream, "HTTP/1.1 413 Content Too Large\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            Io.sleep(200);

            return;
        }

        for 0..seen.count - end - 5 seen[it] = seen[it + end + 4];

        seen.count -= end + 4;

        _, _, after := split_from_left(head, " ");
        _, target := split_from_left(after, " ");

        if target == "/hang-up" return;

        Io.write(stream, reply_to(target));

        if target == "/then-408" {
            Io.sleep(100);
            Io.write(stream, "HTTP/1.1 408 Request Timeout\r\nContent-Length: 7\r\nConnection: close\r\n\r\nexpired");

            return;
        }

        if target == "/then-close" {
            Io.sleep(100);

            return;
        }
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

// A redirect to another origin takes no credentials with it, nor the `Host` the caller wrote for the first one.
cross_origin_redirect :: (api: *Client) {
    headers := Header_Field.[
        .{ name = "Host", value = "virtual.example", id = .HOST },
        .{ name = "Proxy-Authorization", value = "Basic c2VjcmV0" },
        .{ name = "Authorization", value = "Bearer secret" },
        .{ name = "Cookie", value = "session=1" },
    ];

    text := answer(api, .{ url = "/elsewhere", headers = headers });

    check(text == "/arrived", "followed to the other origin: %", text);

    head := heads[heads.count - 1];

    check(!contains(head, "c2VjcmV0"), "no Proxy-Authorization: %", head);
    check(!contains(head, "secret") && !contains(head, "session=1"), "no Authorization or Cookie: %", head);
    check(!contains(head, "virtual.example") && contains(head, "Host: localhost:"), "the new origin's Host: %", head);
}

// What a server sends on a connection nothing was asked on, such as the `408` some send before they close an
// idle one, is not the answer to the next request.
unsolicited_answer :: (api: *Client) {
    close_idle_connections();

    text := answer(api, .{ url = "/then-408" });

    check(text == "/then-408", "the first answer: %", text);

    Io.sleep(300);

    text = answer(api, .{ url = "/after" });
    check(text == "/after", "the next request is not answered by what came unasked: %", text);
}

// A server that closed an idle connection: the next request goes on a new one, a `POST` included, and is sent once.
closed_while_idle :: (api: *Client) {
    close_idle_connections();

    text := answer(api, .{ url = "/then-close" });

    check(text == "/then-close", "the first answer: %", text);

    Io.sleep(300);

    before := heads.count;

    text = answer(api, .{ method = .POST, url = "/once" });
    check(text == "/once" && heads.count == before + 1, "a POST after the close: % (% requests)", text, heads.count - before);

    // A connection that closes after it has taken the request: a POST is not repeated behind the caller's back.
    before = heads.count;
    text = answer(api, .{ method = .POST, url = "/hang-up" });
    check(begins_with(text, "TRANSPORT") && heads.count == before + 1, "a POST that got no answer: % (% requests)", text, heads.count - before);
}

// A server that answers and closes before the upload is over: its answer is the result, not the failed write.
answer_before_upload_ends :: (api: *Client) {
    close_idle_connections();

    big := NewArray(8 * 1024 * 1024, u8);

    defer array_free(big);

    response, error := send(api, .{ method = .POST, url = "/too-large", body = big });

    defer close(*response);

    check(error.kind == .NONE && response.status == 413, "the early answer: % %", response.status, error_text(error));
    check(http_statistics().idle_connections == 0, "and the connection is not kept");
}

// A `Host` or `User-Agent` of the caller's replaces the client's, with or without a field id.
own_host_and_agent :: (api: *Client) {
    headers := Header_Field.[.{ name = "host", value = "virtual.example" }, .{ name = "User-Agent", value = "mine" }];

    answer(api, .{ url = "/own", headers = headers });

    head := heads[heads.count - 1];
    hosts := 0;
    agents := 0;

    for split(head, "\r\n") {
        if begins_with_nocase(it, "Host:") hosts += 1;
        if begins_with_nocase(it, "User-Agent:") agents += 1;
    }

    check(hosts == 1 && agents == 1 && contains(head, "virtual.example") && contains(head, "mine"), "one of each, the caller's: %", head);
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
        cross_origin_redirect(*api);
        unsolicited_answer(*api);
        closed_while_idle(*api);
        answer_before_upload_ends(*api);
        own_host_and_agent(*api);

        close_idle_connections();
        Io.close(listener);
    });

    finish();
}

//= exit 0
