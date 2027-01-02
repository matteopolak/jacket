// The language server protocol over `rpc`, and its coordinate conversion. No UI dependency.
#import "Basic";
#import "String";
#import "Unicode";
Tree :: #import "Extensions/Json";
Rpc :: #import,dir "../rpc";

take_frame :: Rpc.take_frame;
drop_front :: Rpc.drop_front;
quote :: Rpc.quote;
get :: Rpc.get;
number :: Rpc.number;
text :: Rpc.text;
MAX_MESSAGE :: Rpc.MAX_MESSAGE;

Position :: struct {
    line: int;
    character: int;
}

Pending :: struct {
    id: int;
    method: string;
    uri: string;
    version: int;
    cursor: int;
}

Client :: struct {
    #as using stream: Rpc.Stream;
    ready: bool;
    incremental: bool;
    semantic_tokens: bool; // the server answers `textDocument/semanticTokens/full`
    semantic_delta: bool; // and `full/delta`
    semantic_range: bool; // and `range`
    started_at: int;
    next_id: int = 1;
    pending: [..] Pending;
}

// A byte inside a multibyte character rounds down to its start.
position :: (text: string, offset: int) -> Position {
    result: Position;
    at := 0;
    limit := clamp(offset, 0, text.count);

    while at < limit {
        code, width, _ := character_utf8_to_utf32(text.data + at, text.count - at);
        width = max(width, 1);
        if code == 13 && at + 1 < text.count && text[at + 1] == 10 width = 2;
        if at + width > limit break;

        if code == 10 || code == 13 {
            result.line += 1;
            result.character = 0;
        } else {
            result.character += ifx code > 0xffff then 2 else 1;
        }

        at += width;
    }

    return result;
}

// Invalid/out-of-line columns clamp to the line end, never into a UTF-8 sequence.
byte_offset :: (text: string, pos: Position) -> int {
    at := 0;
    line := 0;

    while at < text.count && line < pos.line {
        if text[at] == 10 || text[at] == 13 {
            line += 1;
            if text[at] == 13 && at + 1 < text.count && text[at + 1] == 10 at += 1;
        }

        at += 1;
    }

    column := 0;

    while at < text.count && text[at] != 10 && text[at] != 13 {
        code, width, _ := character_utf8_to_utf32(text.data + at, text.count - at);
        width = max(width, 1);
        units := ifx code > 0xffff then 2 else 1;
        if column + units > pos.character break;

        column += units;
        at += width;
    }

    return at;
}

// Percent encode every non-unreserved byte; slashes and drive colons remain separators.
uri :: (path: string) -> string {
    builder: String_Builder;
    builder.allocator = temp;
    append(*builder, "file://");
    if path.count && path[0] != 47 append(*builder, "/");

    hex :: "0123456789ABCDEF";

    for path {
        c := it;
        if c == 92 c = 47;

        if (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || (c >= 48 && c <= 57) || contains("/-_.~:", string.{ 1, *c }) {
            append(*builder, string.{ 1, *c });
        } else {
            append(*builder, "%");
            append(*builder, slice(hex, c / 16, 1));
            append(*builder, slice(hex, c % 16, 1));
        }
    }

    return builder_to_string(*builder,, temp);
}

path_from_uri :: (value: string) -> string {
    if !begins_with(value, "file:///") return "";

    builder: String_Builder;
    builder.allocator = temp;
    at := 7;

    // A drive path is `file:///C:/x`: the slash before the drive letter is not part of it.
    #if OS == .WINDOWS {
        letter := value.count > 9 && ((value[8] >= 65 && value[8] <= 90) || (value[8] >= 97 && value[8] <= 122));
        if letter && value[9] == 58 at = 8;
    }

    while at < value.count {
        c := value[at];
        if c == 37 && at + 2 < value.count {
            high := hex_digit(value[at + 1]);
            low := hex_digit(value[at + 2]);

            if high < 0 || low < 0 return "";

            c = cast(u8) (high * 16 + low);
            if c == 0 return "";

            at += 2;
        }

        append(*builder, string.{ 1, *c });
        at += 1;
    }

    return builder_to_string(*builder,, temp);
}

hex_digit :: (c: u8) -> int {
    if c >= 48 && c <= 57 return c - 48;
    if c >= 65 && c <= 70 return c - 55;
    if c >= 97 && c <= 102 return c - 87;
    return -1;
}

// Answer a request of the server: `id` is the request's id as JSON text, `result` the result as JSON text.
respond :: (client: *Client, id: string, result: string) {
    Rpc.write(client, tprint("{\"jsonrpc\":\"2.0\",\"id\":%,\"result\":%}", id, result));
}

send :: (client: *Client, method: string, params: string, id: int = 0) {
    body := ifx id > 0 then tprint("{\"jsonrpc\":\"2.0\",\"id\":%,\"method\":%,\"params\":%}", id, quote(method), params)
        else tprint("{\"jsonrpc\":\"2.0\",\"method\":%,\"params\":%}", quote(method), params);

    Rpc.write(client, body);
}

request :: (client: *Client, method: string, params: string, uri: string = "", version: int = 0, cursor: int = 0) -> int {
    if !client.running || client.failed return 0;

    id := client.next_id;

    client.next_id += 1;
    array_add(*client.pending, .{ id = id, method = copy_string(method), uri = copy_string(uri), version = version, cursor = cursor });
    send(client, method, params, id);

    return id;
}

// Remove exactly once. Cancelled/unknown response ids are ignored.
finish :: (client: *Client, id: int) -> Pending, bool {
    for client.pending {
        if it.id != id continue;
        result := it;
        array_ordered_remove_by_index(*client.pending, it_index);
        return result, true;
    }

    return .{}, false;
}

free_pending :: (pending: *Pending) {
    free(pending.method);
    free(pending.uri);
    pending.* = .{};
}

// Cancel the requests about document `uri`. Requests for its semantic tokens are left alone, unless `tokens` is set, which
// cancels only those: they are asked for on their own schedule and answered whatever else was asked. With `keep_completion`
// the requests for a completion list, and for the details of one of its items, are left alone too: the editor takes their
// answer after the user typed on, as long as the typing only lengthened the word.
cancel_document :: (client: *Client, uri: string, tokens := false, keep_completion := false) {
    i := client.pending.count - 1;
    while i >= 0 {
        kept := keep_completion && (client.pending[i].method == "textDocument/completion" || client.pending[i].method == "completionItem/resolve");

        if client.pending[i].uri == uri && !kept && begins_with(client.pending[i].method, "textDocument/semanticTokens") == tokens {
            send(client, "$/cancelRequest", tprint("{\"id\":%}", client.pending[i].id));
            free_pending(*client.pending[i]);
            array_ordered_remove_by_index(*client.pending, i);
        }

        i -= 1;
    }
}

start :: (client: *Client, executable: string, root: string) -> bool {
    command := string.[executable];

    if !Rpc.start(client, command, root) return false;

    client.started_at = to_milliseconds(current_time_monotonic());
    request(client, "initialize", tprint("{\"processId\":null,\"rootUri\":%,\"capabilities\":{\"workspace\":{\"semanticTokens\":{\"refreshSupport\":true}},\"general\":{\"positionEncodings\":[\"utf-16\"]},\"textDocument\":{\"hover\":{\"contentFormat\":[\"markdown\",\"plaintext\"]},\"completion\":{\"contextSupport\":true,\"completionItem\":{\"snippetSupport\":false,\"documentationFormat\":[\"markdown\",\"plaintext\"],\"labelDetailsSupport\":true,\"resolveSupport\":{\"properties\":[\"documentation\",\"detail\",\"additionalTextEdits\"]}},\"completionItemKind\":{\"valueSet\":[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25]}},\"publishDiagnostics\":{\"versionSupport\":true},\"semanticTokens\":{\"requests\":{\"full\":{\"delta\":true},\"range\":true},\"tokenTypes\":[],\"tokenModifiers\":[],\"formats\":[\"relative\"]}}},\"initializationOptions\":{\"trusted\":false}}", quote(uri(root))));

    return true;
}

// Read what the server sent, and give up on one that closed or that never answered `initialize`.
poll :: (client: *Client) {
    if !client.running || client.failed return;

    if !client.ready && to_milliseconds(current_time_monotonic()) - client.started_at > 15000 client.failed = true;

    Rpc.poll(client);

    if client.closed client.failed = true;
}

stop :: (client: *Client) {
    for *client.pending free_pending(it);

    array_free(client.pending);
    Rpc.stop(client);
    client.* = .{};
}

read_position :: (value: *Tree.Json_Value) -> Position {
    return .{ line = number(get(value, "line")), character = number(get(value, "character")) };
}

// One minimal replacement, widened to complete UTF-8 characters and CRLF endings.
change :: (old: string, text: string) -> string {
    start := 0;
    while start < min(text.count, old.count) && text[start] == old[start] start += 1;
    while split_boundary(text, start) || split_boundary(old, start) start -= 1;

    old_end := old.count;
    new_end := text.count;

    while old_end > start && new_end > start && old[old_end - 1] == text[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }

    while split_boundary(old, old_end) || split_boundary(text, new_end) {
        old_end += 1;
        new_end += 1;
    }

    a := position(old, start);
    b := position(old, old_end);

    return tprint("{\"range\":{\"start\":{\"line\":%,\"character\":%},\"end\":{\"line\":%,\"character\":%}},\"text\":%}", a.line, a.character, b.line, b.character, quote(slice(text, start, new_end - start)));
}

split_boundary :: (text: string, at: int) -> bool {
    if at <= 0 || at >= text.count return false;
    return (text[at] & 0xc0) == 0x80 || (text[at - 1] == 13 && text[at] == 10);
}
