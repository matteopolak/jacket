// What a server agrees to for a permessage-deflate offer (RFC 7692 section 7.1).
// test: skip_on(.WASM, reason = "ws_upgrade is native only")
#import "Basic";
#import "Extensions/WebSocket";
Http :: #import "Extensions/Http";

agreed :: (offer: string) -> string {
    headers := Http.Header_Field.[
        .{ name = "Connection", value = "Upgrade" },
        .{ name = "Upgrade", value = "websocket" },
        .{ name = "Sec-WebSocket-Version", value = "13" },
        .{ name = "Sec-WebSocket-Key", value = "dGhlIHNhbXBsZSBub25jZQ==" },
        .{ name = "Sec-WebSocket-Extensions", value = offer },
    ];
    request := Http.Request.{ method = .GET, version = .HTTP_1_1, headers = headers };
    response := ws_upgrade(*request, (connection: *Ws_Connection) {});
    value, _ := Http.find_header(response.headers, "Sec-WebSocket-Extensions");

    assert(response.status == 101);

    return value;
}

main :: () {
    // `client_no_context_takeover` in an offer says the client is able to reset its context for each message. Agreeing
    // would make it do so: it compresses worse, and a new compressor per message cost the Autobahn testsuite's client
    // more memory than a CI runner has.
    value := agreed("permessage-deflate; client_no_context_takeover; client_max_window_bits");

    assert(value == "permessage-deflate; client_max_window_bits=15", "agreed to %", value);

    // `server_no_context_takeover` is a demand on the server, which it agrees to.
    value = agreed("permessage-deflate; server_no_context_takeover; client_no_context_takeover");
    assert(value == "permessage-deflate; server_no_context_takeover", "agreed to %", value);
}

//= exit 0
