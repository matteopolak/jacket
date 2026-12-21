// The incremental parser for requests and responses.
//
// ```jai,ignore
// parser: Parser;
// init(*parser, .REQUEST);
//
// data := bytes_from_the_socket;
//
// while true {
//     used, event := parse(*parser, data);
//     data = advance(data, used);
//
//     if event.kind == {
//         case .HEAD;      handle(parser.head);
//         case .BODY;      collect(event.data);
//         case .END;       respond();
//         case .NEED_MORE; break;              // read more, then call parse again
//         case .ERROR;     reject(parser.error);
//     }
// }
// ```

// A header line of the head or the trailers, as offsets into the buffer that holds it (the buffer
// moves while it grows; strings are made once the head is complete).
//
// ```jai
// #import "String";
//
// text := "Host: example.org";
// span := Span.{ name_start = 0, name_end = 4, value_start = 6, value_end = 17, id = .HOST };
//
// assert(slice(text, span.name_start, span.name_end - span.name_start) == "Host");
// assert(slice(text, span.value_start, span.value_end - span.value_start) == "example.org");
// ```
Span :: struct {
    name_start: int;
    name_end: int;
    value_start: int;
    value_end: int;
    id: Header_Name;
}

// Where the reader is inside a chunk extension (RFC 9112 7.1.1).
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// // The size line `5;name=` stops right after the `=`.
// text := "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n5;name=";
// data: [] u8 = .{ text.count, text.data };
//
// while true {
//     used, event := parse(*parser, data);
//     data = advance(data, used);
//
//     if event.kind == .NEED_MORE break;
// }
//
// assert(parser.ext == .VALUE_START);
// ```
Ext_State :: enum u8 {
    BEFORE_SEMI; // after the size or an extension: blanks, then `;` or CRLF
    NAME_START; // after `;`
    NAME;
    AFTER_NAME; // blanks, then `=`, `;` or CRLF
    VALUE_START; // after `=`
    TOKEN_VALUE;
    QUOTED;
    QUOTED_PAIR;
    AFTER_QUOTED; // right after the closing quote
    AFTER_VALUE;
}

// Where a `Parser` is in a message. It is bookkeeping for the parser itself; callers watch the events `parse` returns instead.
//
// ```jai
// parser: Parser;
// init(*parser, .RESPONSE);
// defer free(*parser);
// assert(parser.state == .START);
//
// text := "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
// data: [] u8 = .{ text.count, text.data };
//
// while true {
//     used, event := parse(*parser, data);
//     data = advance(data, used);
//
//     if event.kind == .HEAD assert(parser.state == .BODY_NONE); // no body follows
//     if event.kind == .END break;
// }
//
// assert(parser.state == .DONE); // `Connection: close`: nothing may follow
// ```
Parser_State :: enum u8 {
    START; // reading the start line and the headers
    BODY_NONE; // the head is out and there is no body: END is next
    BODY_LENGTH;
    BODY_CLOSE;
    CHUNK_SIZE;
    CHUNK_EXT;
    CHUNK_SIZE_LF;
    CHUNK_DATA;
    CHUNK_DATA_CR;
    CHUNK_DATA_LF;
    TRAILERS;
    DONE; // the message ended the connection (Connection: close...): nothing may follow
    SWITCHED;
    FAILED;
}

// An incremental HTTP/1.x parser for one direction of a connection. Start it with `init`, feed it with `parse` in
// pieces of any size, and release it with `free`. The result does not depend on how the bytes were split.
//
// The head (`head`), the trailers and the error are valid as the events say, and the strings in them point into the
// parser's own buffers, so copy what must outlive the next message. One parser handles the messages of one connection one
// after another; it is not safe to use from two threads. The buffers come from `context.allocator`. The fields under
// `Internal` are the parser's state and are not for callers.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// text := "POST /items HTTP/1.1\r\nHost: example.com\r\nContent-Length: 2\r\n\r\nhi";
// data: [] u8 = .{ text.count, text.data };
//
// body: [..] u8;
// defer array_free(body);
//
// while true {
//     used, event := parse(*parser, data);
//     data = advance(data, used);
//
//     if event.kind == .HEAD {
//         assert(parser.head.method == .POST);
//         assert(parser.head.target == "/items");
//         assert(parser.head.content_length == 2);
//     }
//
//     if event.kind == .BODY array_add(*body, ..event.data);
//     if event.kind == .END || event.kind == .NEED_MORE || event.kind == .ERROR break;
// }
//
// assert(string.{ body.count, body.data } == "hi");
// ```
Parser :: struct {
    kind: Parser_Kind;
    limits: Limits;

    // For a response parser: the method of the request being answered. HEAD and CONNECT change
    // how the response body is framed (RFC 9112 6.3), so set it before the response head arrives.
    response_to: Method;

    head: Head; // valid after a HEAD event, until the next message begins
    trailers: [] Header_Field; // valid after END of a chunked body, until the next message begins
    error: Parse_Error;

    state: Parser_State;

    // Internal.
    started: bool; // head bytes of the current message are in `bytes`
    in_headers: bool; // the start line has been read
    bytes: [..] u8; // the head: start line and header lines, CRLFs included
    line_start: int;
    spans: [..] Span;
    list: [..] Header_Field;
    skipped_lines: int;

    // The start line, as offsets into `bytes`.
    method_start: int;
    method_end: int;
    target_start: int;
    target_end: int;
    reason_start: int;
    reason_end: int;
    version: Version;
    status: int;
    method: Method;

    // What the headers seen so far say (note_header).
    content_length_seen: bool;
    content_length: s64;
    encoding_seen: bool;
    coding_list: [..] Transfer_Coding; // every coding of every Transfer-Encoding line, in the order the sender applied them
    host_count: int;
    close: bool;
    keep_alive_token: bool;
    upgrade_token: bool;
    upgrade_header: bool;
    expect_continue: bool;

    remaining: s64; // bytes left in the Content-Length body or the current chunk
    total: s64; // decoded body bytes so far
    chunk_size: s64;
    chunk_digits: int;
    chunk_ext: int; // bytes of the extension so far
    ext: Ext_State;
    ext_token: int; // bytes of the name or value being read
    offset: int; // bytes of this message consumed before the current call

    tbytes: [..] u8; // trailers
    tline_start: int;
    tspans: [..] Span;
    tlist: [..] Header_Field;
}

// Prepares `p` to read requests or responses. Any state the parser had is released first, so it is safe to call on a parser
// that was used. `limits` caps line, head and body sizes (the defaults are in `Limits`); a message over a limit is refused with
// the error kind that maps to the matching status. For a response parser, set `p.response_to` to the request's method before
// the response head arrives.
//
// ```jai
// limits := Limits.{ max_body_size = 4 };
//
// parser: Parser;
// init(*parser, .REQUEST, limits);
// defer free(*parser);
//
// text := "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 10\r\n\r\n0123456789";
// data: [] u8 = .{ text.count, text.data };
//
// failed := false;
// while true {
//     used, event := parse(*parser, data);
//     data = advance(data, used);
//
//     if event.kind == .ERROR failed = true;
//     if event.kind == .ERROR || event.kind == .END || event.kind == .NEED_MORE break;
// }
//
// assert(failed);
// assert(parser.error.kind == .BODY_TOO_LARGE);
// ```
//
// - p: the parser to set up. Whatever it held before is freed.
// - kind: whether it reads requests or responses.
// - limits: size limits for lines, heads, headers and bodies, and a few strictness switches.
init :: (p: *Parser, kind: Parser_Kind, limits := Limits.{}) {
    free(p);
    p.* = .{};
    p.kind = kind;
    p.limits = limits;
}

// Starts over for a new connection, keeping the allocated buffers.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// first := "GET /a HTTP/1.1\r\nHost: x\r\n\r\n";
// _, event := parse(*parser, .{ first.count, first.data });
// assert(event.kind == .HEAD && parser.head.target == "/a");
//
// reset(*parser); // a new connection: starts over and keeps the buffers
// assert(parser.state == .START && parser.kind == .REQUEST);
//
// second := "GET /b HTTP/1.1\r\nHost: x\r\n\r\n";
// _, event = parse(*parser, .{ second.count, second.data });
// assert(event.kind == .HEAD && parser.head.target == "/b");
// ```
reset :: (p: *Parser) {
    kind := p.kind;
    limits := p.limits;

    bytes := p.bytes;
    spans := p.spans;
    list := p.list;
    tbytes := p.tbytes;
    tspans := p.tspans;
    tlist := p.tlist;

    p.* = .{};
    p.kind = kind;
    p.limits = limits;
    p.bytes = bytes;
    p.spans = spans;
    p.list = list;
    p.tbytes = tbytes;
    p.tspans = tspans;
    p.tlist = tlist;
    p.bytes.count = 0;
    p.spans.count = 0;
    p.list.count = 0;
    p.tbytes.count = 0;
    p.tspans.count = 0;
    p.tlist.count = 0;
}

// Releases the parser's buffers. The parser must not be used afterwards, except to start again with `init`. Strings taken
// from its head, trailers or events are invalid after this.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
//
// text := "GET /a HTTP/1.1\r\nHost: x\r\n\r\n";
// parse(*parser, .{ text.count, text.data });
// assert(parser.bytes.count > 0);
//
// free(*parser);
// assert(parser.bytes.data == null);
//
// init(*parser, .RESPONSE); // a freed parser may start again
// free(*parser);
// ```
free :: (p: *Parser) {
    array_reset(*p.bytes);
    array_reset(*p.spans);
    array_reset(*p.list);
    array_reset(*p.coding_list);
    array_reset(*p.tbytes);
    array_reset(*p.tspans);
    array_reset(*p.tlist);
}

// Between messages: gives back the head and trailer storage that grew past `limit` bytes (each of
// the six arrays on its own), so a connection that once saw a huge head does not keep it. The
// previous message's `head` and `trailers` are gone afterwards, like when the next message begins.
// Does nothing while a message is under way.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// text := tprint("GET /a HTTP/1.1\r\nHost: x\r\nX-Pad: %\r\n\r\n", "0123456789012345678901234567890123456789");
// data: [] u8 = .{ text.count, text.data };
//
// while true {
//     used, event := parse(*parser, data);
//     data = advance(data, used);
//
//     if event.kind == .END break;
// }
//
// assert(parser.bytes.allocated > 16);
//
// trim(*parser, 16); // between messages: gives the big buffer back
// assert(parser.bytes.allocated == 0);
// ```
trim :: (p: *Parser, limit: int) {
    if p.started return;

    freed := false;

    if p.bytes.allocated > limit {
        array_reset(*p.bytes);
        freed = true;
    }

    if p.spans.allocated * size_of(Span) > limit {
        array_reset(*p.spans);
        freed = true;
    }

    if p.list.allocated * size_of(Header_Field) > limit {
        array_reset(*p.list);
        freed = true;
    }

    if p.tbytes.allocated > limit {
        array_reset(*p.tbytes);
        freed = true;
    }

    if p.tspans.allocated * size_of(Span) > limit {
        array_reset(*p.tspans);
        freed = true;
    }

    if p.tlist.allocated * size_of(Header_Field) > limit {
        array_reset(*p.tlist);
        freed = true;
    }

    if freed {
        p.head = .{};
        p.trailers = .[];
    }
}

// True when no message has begun: the connection may close without it being an error.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
// assert(idle(*parser)); // nothing has begun
//
// text := "GET / HT";
// parse(*parser, .{ text.count, text.data });
// assert(!idle(*parser)); // inside a request line
// ```
idle :: (p: *Parser) -> bool {
    if p.state != .START return false;

    return !p.started || (!p.in_headers && p.bytes.count == 0);
}

// Drops the first `count` bytes of `data`.
//
// ```jai
// data := "hello";
// bytes: [] u8 = .{ data.count, data.data };
//
// rest := advance(bytes, 2);
// assert(rest.count == 3);
// assert(string.{ rest.count, rest.data } == "llo");
// ```
advance :: inline (data: [] u8, count: int) -> [] u8 {
    result: [] u8;
    result.count = data.count - count;
    result.data = data.data + count;

    return result;
}

// Reads from `data` and returns the number of bytes used and one event. Call again with the
// rest until NEED_MORE (the input is then used up); END and HEAD can come with no bytes used, so
// loop on the event, not on the byte count. BODY data is a slice of `data`.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// text := "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\n\r\nhello";
// body: [..] u8;
// defer array_free(body);
//
// // One byte at a time: the events add up to the same message.
// for 0..text.count - 1 {
//     piece: [] u8 = .{ 1, text.data + it };
//
//     while true {
//         used, event := parse(*parser, piece);
//         piece = advance(piece, used);
//
//         if event.kind == .BODY array_add(*body, ..event.data);
//         if event.kind == .NEED_MORE || event.kind == .END break;
//     }
// }
//
// assert(parser.head.content_length == 5);
// assert(string.{ body.count, body.data } == "hello");
// ```
parse :: (p: *Parser, data: [] u8) -> consumed: int, event: Event {
    event: Event;

    if p.state == {
        case .FAILED;
            event.kind = .ERROR;

            return 0, event;

        case .SWITCHED;
            event.kind = .SWITCHED;

            return 0, event;

        case .DONE;
            if data.count == 0 {
                event.kind = .NEED_MORE;

                return 0, event;
            }

            return 0, fail(p, .DATA_AFTER_CLOSE, "data after a message that ends the connection");

        case .START;
            return parse_head(p, data);

        case .BODY_NONE;
            return 0, finish_message(p);

        case .BODY_LENGTH;
            if data.count == 0 {
                event.kind = .NEED_MORE;

                return 0, event;
            }

            n := data.count;
            if n > p.remaining n = cast(int) p.remaining;

            event.kind = .BODY;
            event.data.count = n;
            event.data.data = data.data;
            p.remaining -= n;
            p.total += n;

            if p.remaining == 0 p.state = .BODY_NONE;

            return n, event;

        case .BODY_CLOSE;
            if data.count == 0 {
                event.kind = .NEED_MORE;

                return 0, event;
            }

            // Up to the limit the bytes are delivered, however the input was split; the first byte past it fails.
            n := data.count;

            if p.limits.max_body_size >= 0 && p.total + n > p.limits.max_body_size {
                n = cast(int) (p.limits.max_body_size - p.total);

                if n <= 0 return 0, fail(p, .BODY_TOO_LARGE, "body is over the size limit");
            }

            p.total += n;
            event.kind = .BODY;
            event.data = data;
            event.data.count = n;

            return n, event;
        case; // Other members deliberately do nothing.
    }

    return parse_chunked(p, data);
}

// The connection has closed. Ends a body that runs until close; reports CLOSED when it fell
// between messages and an UNEXPECTED_EOF error when it fell inside one.
//
// ```jai
// parser: Parser;
// init(*parser, .RESPONSE);
// defer free(*parser);
//
// // No length and no chunking: the body runs until the connection closes.
// text := "HTTP/1.1 200 OK\r\n\r\nhello";
// data: [] u8 = .{ text.count, text.data };
//
// while true {
//     used, event := parse(*parser, data);
//     data = advance(data, used);
//
//     if event.kind == .NEED_MORE break;
// }
//
// assert(parse_eof(*parser).kind == .END);
//
// // A connection that closes inside a message is an error.
// cut: Parser;
// init(*cut, .REQUEST);
// defer free(*cut);
//
// partial := "GET / HT";
// parse(*cut, .{ partial.count, partial.data });
//
// assert(parse_eof(*cut).kind == .ERROR);
// assert(cut.error.kind == .UNEXPECTED_EOF);
// ```
parse_eof :: (p: *Parser) -> Event {
    event: Event;

    if p.state == {
        case .FAILED;
            event.kind = .ERROR;

            return event;

        case .SWITCHED;
            event.kind = .CLOSED;

            return event;

        case .DONE;
            event.kind = .CLOSED;

            return event;

        case .BODY_NONE;
            return finish_message(p);

        case .BODY_CLOSE;
            return finish_message(p);

        case .START;
            if idle(p) {
                event.kind = .CLOSED;

                return event;
            }
        case; // Other members deliberately do nothing.
    }

    return fail(p, .UNEXPECTED_EOF, "the connection closed inside a message");
}

#scope_module

fail :: (p: *Parser, kind: Parse_Error_Kind, message: string) -> Event {
    p.state = .FAILED;
    p.error.kind = kind;
    p.error.message = message;
    p.error.offset = p.offset;

    event: Event;
    event.kind = .ERROR;

    return event;
}

finish_message :: (p: *Parser) -> Event {
    event: Event;
    event.kind = .END;

    switches := false;

    if p.kind == .RESPONSE {
        if p.head.status == HTTP_SWITCHING_PROTOCOLS switches = true;
        if p.response_to == .CONNECT && p.head.status >= HTTP_OK && p.head.status < HTTP_MULTIPLE_CHOICES switches = true;
    }

    p.started = false;
    p.in_headers = false;
    p.offset = 0;

    if switches p.state = .SWITCHED;
    else if !p.head.keep_alive p.state = .DONE;
    else p.state = .START;

    return event;
}

view :: inline (base: *u8, start: int, end: int) -> string {
    result: string;
    result.data = base + start;
    result.count = end - start;

    return result;
}

begin_message :: (p: *Parser) {
    p.started = true;
    p.in_headers = false;
    p.bytes.count = 0;
    p.spans.count = 0;
    p.list.count = 0;
    p.tbytes.count = 0;
    p.tspans.count = 0;
    p.tlist.count = 0;
    p.line_start = 0;
    p.skipped_lines = 0;
    p.offset = 0;
    p.total = 0;
    p.head = .{};
    p.trailers.count = 0;
    p.content_length_seen = false;
    p.content_length = 0;
    p.encoding_seen = false;
    p.coding_list.count = 0;
    p.host_count = 0;
    p.close = false;
    p.keep_alive_token = false;
    p.upgrade_token = false;
    p.upgrade_header = false;
    p.expect_continue = false;
}

// Appends the next line of `data` (from `pos`) to `bytes`. Returns 1 when the line is complete,
// 0 when `data` ran out first, and -1 after recording an error. `too_large` is the error for a
// line over max_line_size.
collect_line :: (p: *Parser, data: [] u8, pos: *int, bytes: *[..] u8, line_start: int, too_large: Parse_Error_Kind, total_limit: int) -> int {
    i := pos.*;
    newline, bad := find_line_end(data, i, bytes.count > line_start && bytes.data[bytes.count - 1] == #char "\r", !p.limits.scalar_scan);

    // The limits apply to the part of the line before a stray CR or LF, so which error comes first
    // does not depend on how the input was split.
    end := data.count;

    if bad {
        end = newline;
        newline = -1;
    } else if newline >= 0 end = newline + 1;

    n := end - i;
    content := bytes.count - line_start + n;

    if newline >= 0 content -= 2; // the CRLF
    else content -= 1; // a CR may be waiting for its LF

    if content > p.limits.max_line_size return fail_line(p, bytes, line_start, too_large, "line is over the length limit");
    if bytes.count + n > total_limit return fail_line(p, bytes, line_start, .HEADERS_TOO_LARGE, "head is over the size limit");
    if bad return fail_line(p, bytes, line_start, .BAD_LINE_ENDING, "a line must end in CRLF, and CR and LF may not appear alone");

    append_bytes(bytes, data.data + i, n);
    pos.* = end;

    if newline < 0 return 0;

    return 1;
}

// Fails on a line being collected, at the start of that line: unlike the bytes of this call, the line's start
// does not depend on how the input was split into calls. `offset` counts the line's earlier pieces already.
fail_line :: (p: *Parser, bytes: *[..] u8, line_start: int, kind: Parse_Error_Kind, message: string) -> int {
    fail(p, kind, message);
    if bytes == *p.bytes p.error.offset = p.offset - (bytes.count - line_start);

    return -1;
}

parse_head :: (p: *Parser, data: [] u8) -> consumed: int, event: Event {
    event: Event;

    if !p.started {
        if data.count == 0 {
            event.kind = .NEED_MORE;

            return 0, event;
        }

        begin_message(p);
    }

    pos := 0;

    while true {
        if pos >= data.count {
            event.kind = .NEED_MORE;

            return data.count, event;
        }

        too_large := Parse_Error_Kind.HEADERS_TOO_LARGE;
        if !p.in_headers && p.kind == .REQUEST too_large = .URI_TOO_LONG;

        // A header line that starts with whitespace is refused at its first byte, before anything
        // else about the line is known, so the error does not depend on how the input was split.
        if p.in_headers && p.bytes.count == p.line_start && is_ows(data[pos]) {
            fail(p, .OBS_FOLD, "line folding is not accepted");
            event.kind = .ERROR;

            return pos, event;
        }

        before := p.bytes.count;
        status := collect_line(p, data, *pos, *p.bytes, p.line_start, too_large, p.limits.max_head_size);

        if status < 0 {
            event.kind = .ERROR;

            return pos, event;
        }

        p.offset += p.bytes.count - before;

        if status == 0 continue;

        done := head_line(p);

        if done < 0 {
            event.kind = .ERROR;

            return pos, event;
        }

        if done > 0 {
            event.kind = .HEAD;

            return pos, event;
        }
    }

    return pos, event;
}

// Handles the line just collected. 1 when the head is complete, 0 for more, -1 on an error.
head_line :: (p: *Parser) -> int {
    count := p.bytes.count;

    if count - p.line_start < 2 || p.bytes[count - 2] != #char "\r" {
        fail(p, .BAD_LINE_ENDING, "a line must end in CRLF");

        return -1;
    }

    start := p.line_start;
    end := count - 2;

    if !p.in_headers {
        if start == end {
            if p.limits.skip_leading_empty_lines && p.skipped_lines < 64 {
                p.skipped_lines += 1;
                p.bytes.count = start;

                return 0;
            }

            fail(p, .BAD_START_LINE, "the message starts with an empty line");

            return -1;
        }

        ok: bool;

        if p.kind == .REQUEST ok = parse_request_line(p, start, end);
        else ok = parse_status_line(p, start, end);

        if !ok return -1;

        p.in_headers = true;
        p.line_start = count;

        return 0;
    }

    if start == end return finish_head(p);

    if p.spans.count >= p.limits.max_headers {
        fail(p, .TOO_MANY_HEADERS, "too many header lines");

        return -1;
    }

    span: Span;

    if !parse_field_line(p, p.bytes.data, start, end, *span, false) return -1;

    span.id = lookup_header_name(view(p.bytes.data, span.name_start, span.name_end));

    if !note_header(p, span.id, view(p.bytes.data, span.value_start, span.value_end)) return -1;

    array_add(*p.spans, span);
    p.line_start = count;

    return 0;
}

// name ":" OWS value OWS, in base[start, end). Refuses obs-fold, whitespace before the colon, a
// name that is not a token and control bytes in the value.
parse_field_line :: (p: *Parser, base: *u8, start: int, end: int, span: *Span, trailer: bool) -> bool {
    if is_ows(base[start]) {
        if trailer fail(p, .BAD_TRAILER, "a trailer line starts with whitespace");
        else {
            // At the line's start, as the early check in parse_head reports it, so the offset does not depend on the split.
            fail(p, .OBS_FOLD, "line folding is not accepted");
            p.error.offset = p.offset - (p.bytes.count - start);
        }

        return false;
    }

    i := start;

    while i < end && is_token_char(base[i]) i += 1;

    if i == start || i >= end || base[i] != #char ":" {
        if trailer {
            fail(p, .BAD_TRAILER, "a trailer needs a token name and a colon");
        } else if i < end && i > start && is_ows(base[i]) {
            fail(p, .WHITESPACE_BEFORE_COLON, "whitespace before the colon of a header");
        } else {
            fail(p, .BAD_HEADER_NAME, "a header needs a token name and a colon");
        }

        return false;
    }

    span.name_start = start;
    span.name_end = i;

    v := i + 1;

    while v < end && is_ows(base[v]) v += 1;

    e := end;

    while e > v && is_ows(base[e - 1]) e -= 1;

    if find_bad_value_byte(base, v, e, !p.limits.scalar_scan) >= 0 {
        if trailer fail(p, .BAD_TRAILER, "a trailer value holds a control byte");
        else fail(p, .BAD_HEADER_VALUE, "a header value holds a control byte");

        return false;
    }

    span.value_start = v;
    span.value_end = e;

    return true;
}

parse_version :: (p: *Parser, text: string) -> bool {
    if text.count != 8 || !begins_with(text, "HTTP/") || text[6] != #char "." || !is_digit(text[5]) || !is_digit(text[7]) {
        fail(p, .BAD_VERSION, "the version must look like HTTP/1.1");

        return false;
    }

    if text[5] != #char "1" || text[7] > #char "1" {
        fail(p, .VERSION_NOT_SUPPORTED, "only HTTP/1.0 and HTTP/1.1 are supported");

        return false;
    }

    if text[7] == #char "0" p.version = .HTTP_1_0;
    else p.version = .HTTP_1_1;

    return true;
}

parse_request_line :: (p: *Parser, start: int, end: int) -> bool {
    base := p.bytes.data;

    first := find_byte(base, start, end, #char " ", !p.limits.scalar_scan);

    if first < 0 {
        fail(p, .BAD_START_LINE, "the request line needs a method, a target and a version");

        return false;
    }

    if first == start {
        fail(p, .BAD_METHOD, "the request line starts with a space");

        return false;
    }

    for start..first - 1 {
        if !is_token_char(base[it]) {
            fail(p, .BAD_METHOD, "the method is not a token");

            return false;
        }
    }

    second := find_byte(base, first + 1, end, #char " ", !p.limits.scalar_scan);

    if second < 0 {
        fail(p, .BAD_START_LINE, "the request line needs a method, a target and a version");

        return false;
    }

    if second == first + 1 {
        fail(p, .BAD_TARGET, "the request target is empty");

        return false;
    }

    if find_bad_target_byte(base, first + 1, second, !p.limits.scalar_scan) >= 0 {
        fail(p, .BAD_TARGET, "the request target holds a space, a control byte or a byte over 0x7e");

        return false;
    }

    if !parse_version(p, view(base, second + 1, end)) return false;

    p.method_start = start;
    p.method_end = first;
    p.target_start = first + 1;
    p.target_end = second;
    p.method = parse_method(view(base, start, first));

    return check_target_form(p);
}

// RFC 9112 3.2: origin-form, absolute-form, authority-form (CONNECT only) and asterisk-form
// (OPTIONS only).
check_target_form :: (p: *Parser) -> bool {
    target := view(p.bytes.data, p.target_start, p.target_end);

    if find_byte(target.data, 0, target.count, #char "#", !p.limits.scalar_scan) >= 0 {
        fail(p, .BAD_TARGET, "the request target holds a fragment");

        return false;
    }

    form := Target_Form.NONE;

    if p.method == .CONNECT {
        form = .AUTHORITY;

        colon := -1;

        for c: target {
            if c == #char "/" || c == #char "?" || c == #char "@" {
                form = .NONE;

                break;
            }

            if c == #char ":" colon = it_index;
        }

        port := target.count - colon - 1;

        if form == .AUTHORITY && (colon < 1 || port < 1 || port > MAX_PORT_DIGITS) form = .NONE;

        if form == .AUTHORITY {
            for slice(target, colon + 1, port) {
                if !is_digit(it) form = .NONE;
            }
        }
    } else if target[0] == #char "/" {
        form = .ORIGIN;
    } else if target == "*" {
        if p.method == .OPTIONS form = .ASTERISK;
    } else {
        // scheme ":" "//"
        i := 0;

        if (target[0] >= #char "a" && target[0] <= #char "z") || (target[0] >= #char "A" && target[0] <= #char "Z") {
            i = 1;

            while i < target.count {
                c := target[i];

                if !((c >= #char "a" && c <= #char "z") || (c >= #char "A" && c <= #char "Z") || is_digit(c) || c == #char "+" || c == #char "-" || c == #char ".") break;

                i += 1;
            }

            if i + 2 < target.count && target[i] == #char ":" && target[i + 1] == #char "/" && target[i + 2] == #char "/" form = .ABSOLUTE;
        }
    }

    if form == .NONE {
        fail(p, .BAD_TARGET, "the request target does not fit the method");

        return false;
    }

    p.head.target_form = form;

    return true;
}

// "HTTP/1.1 200": the version, a space and three status digits.
STATUS_LINE_MIN_SIZE :: 12;
STATUS_DIGITS_AT :: 9;
MAX_PORT_DIGITS :: 5;

parse_status_line :: (p: *Parser, start: int, end: int) -> bool {
    base := p.bytes.data;

    if end - start < STATUS_LINE_MIN_SIZE || base[start + 8] != #char " " {
        // "HTTP/1.1 200": at least the version, SP and three digits
        if end - start < STATUS_LINE_MIN_SIZE {
            if end - start >= "HTTP/".count && !begins_with(view(base, start, end), "HTTP/") {
                fail(p, .BAD_START_LINE, "not an HTTP response");

                return false;
            }

            fail(p, .BAD_START_LINE, "the status line needs a version and a three-digit status");

            return false;
        }

        fail(p, .BAD_START_LINE, "the version must be followed by one space");

        return false;
    }

    if !parse_version(p, view(base, start, start + 8)) return false;

    c0 := base[start + STATUS_DIGITS_AT];
    c1 := base[start + STATUS_DIGITS_AT + 1];
    c2 := base[start + STATUS_DIGITS_AT + 2];

    if !is_digit(c0) || !is_digit(c1) || !is_digit(c2) || c0 < #char "1" || c0 > #char "5" {
        fail(p, .BAD_STATUS, "the status must be three digits from 100 to 599");

        return false;
    }

    p.status = (cast(int) c0 - #char "0") * 100 + (cast(int) c1 - #char "0") * 10 + (cast(int) c2 - #char "0");

    reason_start := start + STATUS_LINE_MIN_SIZE;
    reason_end := end;

    if end > start + STATUS_LINE_MIN_SIZE {
        if base[start + STATUS_LINE_MIN_SIZE] != #char " " {
            fail(p, .BAD_STATUS, "the status must be followed by a space");

            return false;
        }

        reason_start = start + STATUS_LINE_MIN_SIZE + 1;

        if find_bad_value_byte(base, reason_start, reason_end, !p.limits.scalar_scan) >= 0 {
            fail(p, .BAD_STATUS, "the reason phrase holds a control byte");

            return false;
        }
    }

    p.reason_start = reason_start;
    p.reason_end = reason_end;

    return true;
}

// Parses one Content-Length value: 1*DIGIT that fits 63 bits.
parse_content_length :: (value: string) -> s64, bool {
    if value.count == 0 return 0, false;

    result: s64;

    for c: value {
        if !is_digit(c) return 0, false;

        digit := cast(s64) (c - #char "0");

        if result > (0x7fff_ffff_ffff_ffff - digit) / 10 return 0, false;

        result = result * 10 + digit;
    }

    return result, true;
}

// The head is complete: build the strings, then decide the framing (RFC 9112 6.3) and the
// connection behavior. 1 for done, -1 after an error.
finish_head :: (p: *Parser) -> int {
    base := p.bytes.data;

    p.list.count = 0;
    array_reserve(*p.list, p.spans.count);

    for span: p.spans {
        header: Header_Field;
        header.name = view(base, span.name_start, span.name_end);
        header.value = view(base, span.value_start, span.value_end);
        header.id = span.id;

        array_add(*p.list, header);
    }

    head := *p.head;
    head.version = p.version;
    head.headers = p.list;
    head.codings = p.coding_list;
    head.content_length = -1;

    if p.kind == .REQUEST {
        head.method = p.method;
        head.method_text = view(base, p.method_start, p.method_end);
        head.target = view(base, p.target_start, p.target_end);
    } else {
        head.status = p.status;
        head.reason = view(base, p.reason_start, p.reason_end);
        head.informational = p.status < HTTP_OK && p.status != HTTP_SWITCHING_PROTOCOLS;
    }

    content_length_seen := p.content_length_seen;
    content_length := p.content_length;
    encoding_seen := p.encoding_seen;
    host_count := p.host_count;
    close := p.close;
    keep_alive := p.keep_alive_token;
    upgrade_token := p.upgrade_token;
    upgrade_header := p.upgrade_header;
    expect_continue := p.expect_continue;

    if p.kind == .REQUEST {
        if host_count > 1 {
            fail(p, .DUPLICATE_HOST, "more than one Host header");

            return -1;
        }

        if host_count == 0 && p.version == .HTTP_1_1 && p.limits.require_host {
            fail(p, .MISSING_HOST, "an HTTP/1.1 request needs a Host header");

            return -1;
        }
    }

    if encoding_seen {
        if content_length_seen {
            fail(p, .CONTENT_LENGTH_WITH_TRANSFER_ENCODING, "Content-Length and Transfer-Encoding together");

            return -1;
        }

        if p.version == .HTTP_1_0 {
            fail(p, .BAD_TRANSFER_ENCODING, "Transfer-Encoding does not exist in HTTP/1.0");

            return -1;
        }

        verdict := judge_codings(p);

        if verdict.kind != .NONE {
            fail(p, verdict.kind, verdict.message);

            return -1;
        }
    }

    // Framing.
    kind := Body_Kind.NONE;
    no_body := false;

    if p.kind == .RESPONSE {
        status := p.status;

        if status < HTTP_OK || status == HTTP_NO_CONTENT || status == HTTP_NOT_MODIFIED no_body = true;
        if p.response_to == .HEAD no_body = true;
        if p.response_to == .CONNECT && status >= HTTP_OK && status < HTTP_MULTIPLE_CHOICES no_body = true;
    }

    if content_length_seen head.content_length = content_length;

    if no_body {
        kind = .NONE;
    } else if encoding_seen {
        kind = ifx p.coding_list[p.coding_list.count - 1] == .CHUNKED then Body_Kind.CHUNKED else Body_Kind.UNTIL_CLOSE;
    } else if content_length_seen {
        if content_length > 0 kind = .LENGTH;
    } else if p.kind == .RESPONSE {
        kind = .UNTIL_CLOSE;
    }

    if kind == .LENGTH && p.limits.max_body_size >= 0 && content_length > p.limits.max_body_size {
        fail(p, .BODY_TOO_LARGE, "Content-Length is over the body size limit");

        return -1;
    }

    head.body = kind;

    if p.version == .HTTP_1_1 head.keep_alive = !close;
    else head.keep_alive = keep_alive && !close;

    if kind == .UNTIL_CLOSE head.keep_alive = false;

    head.upgrade = upgrade_token && upgrade_header;
    head.expect_continue = expect_continue && p.version == .HTTP_1_1 && kind != .NONE;

    if kind == {
        case .NONE;
            p.state = .BODY_NONE;

        case .LENGTH;
            p.state = .BODY_LENGTH;
            p.remaining = content_length;

        case .CHUNKED;
            p.state = .CHUNK_SIZE;
            p.chunk_size = 0;
            p.chunk_digits = 0;

        case .UNTIL_CLOSE;
            p.state = .BODY_CLOSE;
    }

    return 1;
}

// Looks at a header as its line arrives: framing, connection and Host rules that can fail at
// once, so a bad message is refused without waiting for the rest of its head.
note_header :: (p: *Parser, id: Header_Name, value: string) -> bool {
    if id == {
        case .CONTENT_LENGTH;
            if p.content_length_seen {
                fail(p, .DUPLICATE_CONTENT_LENGTH, "Content-Length appears twice");

                return false;
            }

            parsed, ok := parse_content_length(value);

            if !ok {
                fail(p, .BAD_CONTENT_LENGTH, "Content-Length must be digits that fit 63 bits");

                return false;
            }

            p.content_length_seen = true;
            p.content_length = parsed;

        case .TRANSFER_ENCODING;
            p.encoding_seen = true;

            message := scan_transfer_encoding(value, *p.coding_list);

            if message.count > 0 {
                fail(p, .BAD_TRANSFER_ENCODING, message);

                return false;
            }

        case .HOST;
            p.host_count += 1;

            if p.kind == .REQUEST && p.host_count > 1 {
                fail(p, .DUPLICATE_HOST, "more than one Host header");

                return false;
            }

            if !host_value_ok(value) {
                fail(p, .BAD_HEADER_VALUE, "Host is not a host name");

                return false;
            }

        case .CONNECTION;
            if has_token(value, "close") || has_word(value, "close") p.close = true;
            if has_token(value, "keep-alive") p.keep_alive_token = true;
            if has_token(value, "upgrade") p.upgrade_token = true;

        case .UPGRADE;
            p.upgrade_header = true;

        case .EXPECT;
            if p.kind == .REQUEST {
                if !equal_nocase(value, "100-continue") {
                    fail(p, .BAD_EXPECT, "the only expectation supported is 100-continue");

                    return false;
                }

                p.expect_continue = true;
            }
        case; // Other members deliberately do nothing.
    }

    if p.content_length_seen && p.encoding_seen {
        fail(p, .CONTENT_LENGTH_WITH_TRANSFER_ENCODING, "Content-Length and Transfer-Encoding together");

        return false;
    }

    return true;
}

// Reads a Transfer-Encoding value as a list of codings and appends them to `list`. Returns why
// the value is refused, or an empty string: an empty list element, a name that is not a token,
// chunked twice, a name that merely contains `chunked`, or more codings than a message may have.
scan_transfer_encoding :: (value: string, list: *[..] Transfer_Coding) -> string {
    i := 0;

    while i <= value.count {
        end := i;

        while end < value.count && value[end] != #char "," end += 1;

        start := i;
        stop := end;

        while start < stop && is_ows(value[start]) start += 1;
        while stop > start && is_ows(value[stop - 1]) stop -= 1;

        item := slice(value, start, stop - start);

        if item.count == 0 return "Transfer-Encoding has an empty list element";

        for item {
            if !is_token_char(it) return "Transfer-Encoding holds something that is not a coding name";
        }

        coding := coding_named(item);

        // `chunkedchunked` is no coding: a parser that matches on a prefix or a suffix would frame it as chunked.
        if coding == .OTHER && find_nocase(item, "chunked") >= 0 return "Transfer-Encoding names a coding that merely contains chunked";

        if coding == .CHUNKED {
            for list.* {
                if it == .CHUNKED return "Transfer-Encoding applies chunked twice";
            }
        }

        if list.count >= MAX_CODINGS return "Transfer-Encoding lists too many codings";

        array_add(list, coding);

        i = end + 1;
    }

    return "";
}

MAX_CODINGS :: 16;

// The coding `name` stands for (RFC 9112 7): the names HTTP registers that the codec understands, `x-gzip` as gzip (7.2),
// and OTHER for the rest.
coding_named :: (name: string) -> Transfer_Coding {
    if equal_nocase(name, "chunked") return .CHUNKED;
    if equal_nocase(name, "deflate") return .DEFLATE;
    if equal_nocase(name, "gzip") || equal_nocase(name, "x-gzip") return .GZIP;

    return .OTHER;
}

// The name of `coding` as it is written in Transfer-Encoding.
coding_name :: (coding: Transfer_Coding) -> string {
    if coding == .CHUNKED return "chunked";
    if coding == .DEFLATE return "deflate";
    if coding == .GZIP return "gzip";

    return "other";
}

// The first coding the Transfer-Encoding headers name that the codec cannot decode, or an empty string.
first_unknown_coding :: (headers: [] Header_Field) -> string {
    for header: headers {
        if !equal_nocase(header.name, "transfer-encoding") continue;

        start := 0;

        for 0..header.value.count {
            if it < header.value.count && header.value[it] != #char "," continue;

            item := slice(header.value, start, it - start);

            while item.count > 0 && is_ows(item[0]) item = slice(item, 1, item.count - 1);
            while item.count > 0 && is_ows(item[item.count - 1]) item.count -= 1;

            if item.count > 0 && coding_named(item) == .OTHER return item;

            start = it + 1;
        }
    }

    return "";
}

find_nocase :: (text: string, needle: string) -> int {
    if needle.count == 0 return 0;

    for 0..text.count - needle.count {
        if equal_nocase(slice(text, it, needle.count), needle) return it;
    }

    return -1;
}

// What the Transfer-Encoding lines of the message allow. A request must end in chunked (RFC 9112 6.3: its length
// cannot be known otherwise) and may only have codings that can be undone (6.1: 501 otherwise). A response whose
// last coding is not chunked ends with the connection, and a coding that is not understood is for the reader to
// deal with.
judge_codings :: (p: *Parser) -> Parse_Error {
    verdict: Parse_Error;

    if p.kind == .RESPONSE return verdict;

    list := p.coding_list;

    for list {
        if it == .CHUNKED && it_index != list.count - 1 {
            verdict.kind = .BAD_TRANSFER_ENCODING;
            verdict.message = "chunked must be the last transfer coding of a request";

            return verdict;
        }
    }

    for list {
        if it == .OTHER {
            verdict.kind = .UNSUPPORTED_TRANSFER_ENCODING;
            verdict.message = "the transfer coding is not one the server can decode";

            return verdict;
        }
    }

    if list[list.count - 1] != .CHUNKED {
        verdict.kind = .BAD_TRANSFER_ENCODING;
        verdict.message = "Transfer-Encoding must end in chunked";
    }

    return verdict;
}

// Whether `word` is one of the blank-separated words of `value`. A Connection value such as `close foo` is not a
// token list, but it still asks for the connection to close: reading past it as keep-alive would let the bytes
// after the message be taken for the next request.
has_word :: (value: string, word: string) -> bool {
    start := 0;

    for 0..value.count {
        if it < value.count && !is_ows(value[it]) && value[it] != #char "," continue;

        if it > start && equal_nocase(slice(value, start, it - start), word) return true;

        start = it + 1;
    }

    return false;
}

// A Host value may not hold blanks, userinfo or path separators.
host_value_ok :: (value: string) -> bool {
    for c: value {
        if c == #char " " || c == #char "\t" || c == #char "@" || c == #char "/" || c == #char "\\" || c == #char "," return false;
    }

    return true;
}

#scope_export
