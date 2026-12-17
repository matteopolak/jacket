#import "Basic";
#import "Extensions/WebSocket";

main :: () {
    accept := ws_accept_key("dGhlIHNhbXBsZSBub25jZQ==");

    assert(accept == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    free(accept);
    compression, error := ws_negotiate("permessage-deflate; server_no_context_takeover; client_max_window_bits=10; server_max_window_bits=12");

    assert(error.kind == .NONE && compression.enabled && compression.client_max_window_bits == 10 && compression.server_max_window_bits == 12);
    _, error = ws_negotiate("permessage-deflate; server_max_window_bits=7");
    assert(error.kind == .HANDSHAKE);
    _, error = ws_negotiate("permessage-deflate; client_no_context_takeover; client_no_context_takeover");
    assert(error.kind == .HANDSHAKE);
    _, error = ws_negotiate("permessage-deflate; client_max_window_bits", .CLIENT);
    assert(error.kind == .HANDSHAKE);
    _, error = ws_negotiate("permessage-deflate;", .CLIENT);
    assert(error.kind == .HANDSHAKE);
    _, error = ws_negotiate("permessage-deflate,", .CLIENT);
    assert(error.kind == .HANDSHAKE);

    // A client offers permessage-deflate several times, most wanted first (RFC 7692 section 5); a server takes the first it can use.
    compression, error = ws_negotiate("permessage-deflate; server_max_window_bits=9, permessage-deflate; client_no_context_takeover");

    assert(error.kind == .NONE && compression.enabled && compression.server_max_window_bits == 9 && !compression.client_no_context_takeover);
    compression, error = ws_negotiate("permessage-deflate; level=3, permessage-deflate; server_no_context_takeover; level=4, permessage-deflate; client_no_context_takeover");

    assert(error.kind == .NONE && compression.enabled && compression.client_no_context_takeover && !compression.server_no_context_takeover);
    _, error = ws_negotiate("permessage-deflate; level=3, permessage-deflate; server_max_window_bits=7");
    assert(error.kind == .HANDSHAKE);
    _, error = ws_negotiate("permessage-deflate, permessage-deflate", .CLIENT);
    assert(error.kind == .HANDSHAKE);
}

//= exit 0
