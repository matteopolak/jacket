// Returns the `Sec-WebSocket-Accept` value for a client's `Sec-WebSocket-Key`: the base64 SHA-1
// of the key and the protocol's fixed GUID. The result is allocated; free it.
//
// ```jai
// accept := ws_accept_key("dGhlIHNhbXBsZSBub25jZQ==");
// defer free(accept);
// assert(accept == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
// ```
ws_accept_key :: (key: string) -> string {
    input := alloc_string(key.count + WS_GUID.count);

    defer free(input);
    if key.count memcpy(input.data, key.data, key.count);

    memcpy(input.data + key.count, WS_GUID.data, WS_GUID.count);
    digest := Digest.digest(.SHA1, input);

    return Base64.base64_encode(string.{ digest.bytes.count, digest.bytes.data });
}

// Parses a `Sec-WebSocket-Extensions` header into permessage-deflate settings; `enabled` stays
// false when the header offers no permessage-deflate. With `role = .CLIENT`, the value is a
// server's answer, where any other extension is an error and a window parameter must state its bits. A malformed, duplicate or unknown
// parameter fails with `.HANDSHAKE`, and a header over 8192 bytes with `.LIMIT`. A client's header may offer permessage-deflate
// several times, most wanted first: the server's reading takes the first offer that is valid, and fails only when none is.
//
// ```jai
// deflate, error := ws_negotiate("permessage-deflate; client_max_window_bits=10");
// assert(error.kind == .NONE && deflate.enabled && deflate.client_max_window_bits == 10);
// _, bad := ws_negotiate("permessage-deflate; level=3");
// assert(bad.kind == .HANDSHAKE);
// ```
ws_negotiate :: (value: string, role := Ws_Role.SERVER) -> Ws_Deflate, Ws_Error {
    if value.count > 8192 return .{}, .{ .LIMIT, "extension header too large", 0 };

    remaining := value;
    result: Ws_Deflate;
    first_error: Ws_Error;
    offset := 0;

    while remaining.count {
        more, offer, rest := cut(remaining, #char ",");
        if more && trim(rest, " \t").count == 0 return .{}, .{ .HANDSHAKE, "empty extension", offset + offer.count };

        has_params, name, params := cut(offer, #char ";");
        if has_params && trim(params, " \t").count == 0 return .{}, .{ .HANDSHAKE, "empty extension parameter", offset + offer.count };

        if trim(name, " \t") != "permessage-deflate" {
            if role == .CLIENT return .{}, .{ .HANDSHAKE, "unsolicited extension", offset };
            remaining = rest;
            offset = value.count - rest.count;
            continue;
        }

        if role == .CLIENT {
            if result.enabled return .{}, .{ .HANDSHAKE, "duplicate extension", offset };

            parsed, error := parse_deflate_offer(params, role, offset, offer.count);

            if error.kind != .NONE return .{}, error;

            result = parsed;
        } else if !result.enabled {
            // A client lists its offers by preference: a server takes the first one it can use.
            parsed, error := parse_deflate_offer(params, role, offset, offer.count);

            if error.kind == .NONE result = parsed;
            else if first_error.kind == .NONE first_error = error;
        }

        remaining = rest;
        offset = value.count - rest.count;
    }

    if !result.enabled return .{}, first_error;

    return result, .{};
}

#scope_module
#import "String";
Base64 :: #import "Base64";
Digest :: #import "Extensions/Digest";

WS_GUID :: "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

cut :: (value: string, separator: u8) -> bool, string, string {
    found, before, after := split_from_left(value, separator);
    if !found return false, value, "";
    return true, before, after;
}

// The parameters of one permessage-deflate offer; `offset` and `length` place the offer in the header, for errors.
parse_deflate_offer :: (offered: string, role: Ws_Role, offset: int, length: int) -> Ws_Deflate, Ws_Error {
    params := offered;
    result: Ws_Deflate;
    seen: u8;

    result.enabled = true;

    while params.count {
        more_params, param, after := cut(params, #char ";");
        if more_params && trim(after, " \t").count == 0 return .{}, .{ .HANDSHAKE, "empty extension parameter", offset + length };

        has_value, key, val := cut(trim(param, " \t"), #char "=");
        key = trim(key, " \t");
        val = trim(val, " \t");
        bit: u8;
        if key == "server_no_context_takeover" bit = 1;
        else if key == "client_no_context_takeover" bit = 2;
        else if key == "server_max_window_bits" bit = 4;
        else if key == "client_max_window_bits" bit = 8;
        else return .{}, .{ .HANDSHAKE, "unknown compression parameter", offset + length - params.count };
        if seen & bit return .{}, .{ .HANDSHAKE, "duplicate compression parameter", offset + length - params.count };

        seen |= bit;

        if bit <= 2 {
            if has_value return .{}, .{ .HANDSHAKE, "unexpected parameter value", offset };
            if bit == 1 result.server_no_context_takeover = true;
            else result.client_no_context_takeover = true;
        } else {
            bits := 15;

            if !has_value {
                if bit == 4 || role == .CLIENT return .{}, .{ .HANDSHAKE, "missing window bits", offset };
            } else {
                if val.count >= 2 && val[0] == #char "\"" && val[val.count - 1] == #char "\"" val = slice(val, 1, val.count - 2);
                if val == "8" bits = 8;
                else if val == "9" bits = 9;
                else if val == "10" bits = 10;
                else if val == "11" bits = 11;
                else if val == "12" bits = 12;
                else if val == "13" bits = 13;
                else if val == "14" bits = 14;
                else if val != "15" return .{}, .{ .HANDSHAKE, "invalid window bits", offset };
            }

            if bit == 4 {
                result.server_max_window_bits = bits;
                result.server_window_present = true;
            } else {
                result.client_max_window_bits = bits;
                result.client_window_present = true;
            }
        }

        params = after;
    }

    return result, .{};
}

extension_text :: (p: Ws_Deflate) -> string {
    builder: String_Builder;
    builder.allocator = temp;
    append(*builder, "permessage-deflate");
    if p.server_no_context_takeover append(*builder, "; server_no_context_takeover");
    if p.client_no_context_takeover append(*builder, "; client_no_context_takeover");
    if p.server_window_present print_to_builder(*builder, "; server_max_window_bits=%", p.server_max_window_bits);
    if p.client_window_present print_to_builder(*builder, "; client_max_window_bits=%", p.client_max_window_bits);

    return builder_to_string(*builder,, temp);
}

valid_token :: (value: string) -> bool {
    if value.count == 0 return false;

    for value {
        if (it >= #char "a" && it <= #char "z") || (it >= #char "A" && it <= #char "Z") || (it >= #char "0" && it <= #char "9") continue;
        if contains("!#$%&'*+-.^_`|~", string.{ 1, *it }) continue;
        return false;
    }

    return true;
}
