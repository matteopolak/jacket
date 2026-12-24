// The vocabulary of the codec: methods, versions, well-known header names, errors, limits and the
// head of a message.

// The request methods the codec knows. A token that is not one of them is `.OTHER` and its spelling stays in
// `Head.method_text`. `parse_method` turns text into a `Method` and `method_name` turns it back.
//
// ```jai
// assert(parse_method("PATCH") == .PATCH);
// assert(parse_method("get") == .OTHER); // method names are case-sensitive
// assert(method_name(.DELETE) == "DELETE");
// ```
Method :: enum u8 {
    OTHER; // any other token: the spelling is in Head.method_text
    GET;
    HEAD;
    POST;
    PUT;
    DELETE;
    CONNECT;
    OPTIONS;
    TRACE;
    PATCH;
}

// The spelling of `method` on the wire, such as `"GET"`. `.OTHER` has no spelling of its own and gives `""`; use
// `Head.method_text` for the token a request actually carried. The string is a constant. The client refuses to send `.OTHER`
// (`.INVALID_METHOD`).
//
// ```jai
// assert(method_name(.GET) == "GET");
// assert(method_name(.OTHER) == "");
// ```
method_name :: (method: Method) -> string {
    if method == {
        case .GET; return "GET";
        case .HEAD; return "HEAD";
        case .POST; return "POST";
        case .PUT; return "PUT";
        case .DELETE; return "DELETE";
        case .CONNECT; return "CONNECT";
        case .OPTIONS; return "OPTIONS";
        case .TRACE; return "TRACE";
        case .PATCH; return "PATCH";
        case; // Other members deliberately do nothing.
    }

    return "";
}

// The Method for a token (case-sensitive: method names are). Unknown tokens are .OTHER.
//
// ```jai
// assert(parse_method("GET") == .GET);
// assert(parse_method("PATCH") == .PATCH);
// assert(parse_method("PURGE") == .OTHER); // not one the codec knows
// assert(parse_method("get") == .OTHER); // case-sensitive
// ```
parse_method :: (text: string) -> Method {
    if text == {
        case "GET"; return .GET;
        case "HEAD"; return .HEAD;
        case "POST"; return .POST;
        case "PUT"; return .PUT;
        case "DELETE"; return .DELETE;
        case "CONNECT"; return .CONNECT;
        case "OPTIONS"; return .OPTIONS;
        case "TRACE"; return .TRACE;
        case "PATCH"; return .PATCH;
    }

    return .OTHER;
}

// The HTTP versions the codec speaks: `HTTP_1_0` and `HTTP_1_1`. Anything else in a start line is refused as
// `.VERSION_NOT_SUPPORTED` (or `.BAD_VERSION` when it is not shaped like a version).
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// text := "GET / HTTP/1.0\r\n\r\n";
// _, event := parse(*parser, .{ text.count, text.data });
//
// assert(event.kind == .HEAD);
// assert(parser.head.version == .HTTP_1_0);
// assert(version_name(parser.head.version) == "HTTP/1.0");
// assert(!parser.head.keep_alive); // HTTP/1.0 closes unless asked to keep the connection
// ```
Version :: enum u8 {
    HTTP_1_0;
    HTTP_1_1;
}

// The text of `version` as it appears in a start line, `"HTTP/1.0"` or `"HTTP/1.1"`. The string is a constant.
//
// ```jai
// assert(version_name(.HTTP_1_0) == "HTTP/1.0");
// assert(version_name(.HTTP_1_1) == "HTTP/1.1");
// ```
version_name :: (version: Version) -> string {
    if version == .HTTP_1_0 return "HTTP/1.0";

    return "HTTP/1.1";
}

// A transfer coding (RFC 9112 7) named in a Transfer-Encoding header. `Head.codings` lists them in the order the
// sender applied them, so the last one frames the body and the others are undone in reverse after it.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// text := "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: gzip, chunked\r\n\r\n";
// parse(*parser, .{ text.count, text.data });
//
// assert(parser.head.codings.count == 2);
// assert(parser.head.codings[0] == .GZIP && parser.head.codings[1] == .CHUNKED);
// ```
Transfer_Coding :: enum u8 {
    CHUNKED;
    DEFLATE; // the zlib format (RFC 1950), as `deflate` means in HTTP
    GZIP; // also `x-gzip`
    OTHER; // any other name: a request that uses it is refused with 501
}

// What shape the request target has (RFC 9112 3.2).
//
// ```jai
// form_of :: (text: string, kind: Parser_Kind = .REQUEST) -> Target_Form {
//     parser: Parser;
//     init(*parser, kind);
//     defer free(*parser);
//
//     parse(*parser, .{ text.count, text.data });
//
//     return parser.head.target_form;
// }
//
// main :: () {
//     assert(form_of("GET /users?id=7 HTTP/1.1\r\nHost: a\r\n\r\n") == .ORIGIN);
//     assert(form_of("GET http://a/users HTTP/1.1\r\nHost: a\r\n\r\n") == .ABSOLUTE);
//     assert(form_of("CONNECT a:443 HTTP/1.1\r\nHost: a:443\r\n\r\n") == .AUTHORITY);
//     assert(form_of("OPTIONS * HTTP/1.1\r\nHost: a\r\n\r\n") == .ASTERISK);
//     assert(form_of("HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n", .RESPONSE) == .NONE);
// }
// ```
Target_Form :: enum u8 {
    NONE; // a response
    ORIGIN; // /path?query
    ABSOLUTE; // http://host/path
    AUTHORITY; // host:port, CONNECT only
    ASTERISK; // *, OPTIONS only
}

// How a message body is delimited.
//
// ```jai
// body_of :: (text: string, kind: Parser_Kind = .REQUEST) -> Body_Kind {
//     parser: Parser;
//     init(*parser, kind);
//     defer free(*parser);
//
//     parse(*parser, .{ text.count, text.data });
//
//     return parser.head.body;
// }
//
// main :: () {
//     assert(body_of("GET / HTTP/1.1\r\nHost: a\r\n\r\n") == .NONE);
//     assert(body_of("POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 2\r\n\r\nhi") == .LENGTH);
//     assert(body_of("POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n") == .CHUNKED);
//     assert(body_of("HTTP/1.1 200 OK\r\n\r\nhi", .RESPONSE) == .UNTIL_CLOSE);
// }
// ```
Body_Kind :: enum u8 {
    NONE;
    LENGTH; // Content-Length bytes
    CHUNKED;
    UNTIL_CLOSE; // responses only: the body ends when the connection does
}

// Well-known header names. Parsed headers carry the id so code can compare an enum instead of
// strings; HEADER_NAMES holds the canonical spelling the writers use.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// text := "GET / HTTP/1.1\r\nHost: example.com\r\nX-Mine: 1\r\n\r\n";
// parse(*parser, .{ text.count, text.data });
//
// headers := parser.head.headers;
// assert(headers[0].id == .HOST); // a well-known name: compare the id, not the text
// assert(headers[1].id == .UNKNOWN);
// assert(header_name_string(.HOST) == "Host");
// ```
Header_Name :: enum u8 {
    UNKNOWN;
    ACCEPT;
    ACCEPT_CHARSET;
    ACCEPT_ENCODING;
    ACCEPT_LANGUAGE;
    ACCEPT_RANGES;
    ACCESS_CONTROL_ALLOW_CREDENTIALS;
    ACCESS_CONTROL_ALLOW_HEADERS;
    ACCESS_CONTROL_ALLOW_METHODS;
    ACCESS_CONTROL_ALLOW_ORIGIN;
    ACCESS_CONTROL_EXPOSE_HEADERS;
    ACCESS_CONTROL_MAX_AGE;
    ACCESS_CONTROL_REQUEST_HEADERS;
    ACCESS_CONTROL_REQUEST_METHOD;
    AGE;
    ALLOW;
    AUTHORIZATION;
    CACHE_CONTROL;
    CONNECTION;
    CONTENT_DISPOSITION;
    CONTENT_ENCODING;
    CONTENT_LANGUAGE;
    CONTENT_LENGTH;
    CONTENT_LOCATION;
    CONTENT_RANGE;
    CONTENT_TYPE;
    COOKIE;
    DATE;
    ETAG;
    EXPECT;
    EXPIRES;
    FORWARDED;
    FROM;
    HOST;
    IF_MATCH;
    IF_MODIFIED_SINCE;
    IF_NONE_MATCH;
    IF_RANGE;
    IF_UNMODIFIED_SINCE;
    KEEP_ALIVE;
    LAST_MODIFIED;
    LINK;
    LOCATION;
    MAX_FORWARDS;
    ORIGIN;
    PRAGMA;
    PROXY_AUTHENTICATE;
    PROXY_AUTHORIZATION;
    PROXY_CONNECTION;
    RANGE;
    REFERER;
    RETRY_AFTER;
    SEC_WEBSOCKET_ACCEPT;
    SEC_WEBSOCKET_KEY;
    SEC_WEBSOCKET_PROTOCOL;
    SEC_WEBSOCKET_VERSION;
    SERVER;
    SET_COOKIE;
    TE;
    TRAILER;
    TRANSFER_ENCODING;
    UPGRADE;
    USER_AGENT;
    VARY;
    VIA;
    WARNING;
    WWW_AUTHENTICATE;
    X_FORWARDED_FOR;
    X_FORWARDED_HOST;
    X_FORWARDED_PROTO;
    X_REQUEST_ID;
}

// Indexed by Header_Name.
HEADER_NAMES :: string.[
    "",
    "Accept",
    "Accept-Charset",
    "Accept-Encoding",
    "Accept-Language",
    "Accept-Ranges",
    "Access-Control-Allow-Credentials",
    "Access-Control-Allow-Headers",
    "Access-Control-Allow-Methods",
    "Access-Control-Allow-Origin",
    "Access-Control-Expose-Headers",
    "Access-Control-Max-Age",
    "Access-Control-Request-Headers",
    "Access-Control-Request-Method",
    "Age",
    "Allow",
    "Authorization",
    "Cache-Control",
    "Connection",
    "Content-Disposition",
    "Content-Encoding",
    "Content-Language",
    "Content-Length",
    "Content-Location",
    "Content-Range",
    "Content-Type",
    "Cookie",
    "Date",
    "ETag",
    "Expect",
    "Expires",
    "Forwarded",
    "From",
    "Host",
    "If-Match",
    "If-Modified-Since",
    "If-None-Match",
    "If-Range",
    "If-Unmodified-Since",
    "Keep-Alive",
    "Last-Modified",
    "Link",
    "Location",
    "Max-Forwards",
    "Origin",
    "Pragma",
    "Proxy-Authenticate",
    "Proxy-Authorization",
    "Proxy-Connection",
    "Range",
    "Referer",
    "Retry-After",
    "Sec-WebSocket-Accept",
    "Sec-WebSocket-Key",
    "Sec-WebSocket-Protocol",
    "Sec-WebSocket-Version",
    "Server",
    "Set-Cookie",
    "TE",
    "Trailer",
    "Transfer-Encoding",
    "Upgrade",
    "User-Agent",
    "Vary",
    "Via",
    "Warning",
    "WWW-Authenticate",
    "X-Forwarded-For",
    "X-Forwarded-Host",
    "X-Forwarded-Proto",
    "X-Request-Id",
];

// The number of entries in `Header_Name`, `.UNKNOWN` included. Use it to size a table indexed by header id.
//
// ```jai
// seen: [HEADER_NAME_COUNT] bool; // one slot per header id, `.UNKNOWN` included
//
// seen[cast(int) Header_Name.HOST] = true;
// assert(seen.count == HEADER_NAME_COUNT);
// assert(header_name_string(.UNKNOWN) == "");
// ```
HEADER_NAME_COUNT :: HEADER_NAMES.count;

#assert HEADER_NAME_COUNT == 71;

// The canonical spelling of a well-known header, as the writers send it. `.UNKNOWN`, and a value the enum does not declare,
// have no spelling and give `""`. The string is a constant.
//
// ```jai
// assert(header_name_string(.CONTENT_TYPE) == "Content-Type");
// assert(header_name_string(.WWW_AUTHENTICATE) == "WWW-Authenticate");
// assert(HEADER_NAME_COUNT == 71);
// ```
header_name_string :: (id: Header_Name) -> string {
    if cast(int) id >= HEADER_NAMES.count return "";

    return HEADER_NAMES[cast(int) id];
}

#scope_module

HEADER_TABLE_SIZE :: 256;
FNV_PRIME :: 16777619;

HTTP_SWITCHING_PROTOCOLS :: 101;
HTTP_OK :: 200;
HTTP_NO_CONTENT :: 204;
HTTP_MULTIPLE_CHOICES :: 300;
HTTP_MOVED_PERMANENTLY :: 301;
HTTP_FOUND :: 302;
HTTP_SEE_OTHER :: 303;
HTTP_NOT_MODIFIED :: 304;
HTTP_TEMPORARY_REDIRECT :: 307;
HTTP_PERMANENT_REDIRECT :: 308;
HTTP_BAD_REQUEST :: 400;
HTTP_LAST_STATUS :: 599;

header_hash :: inline (name: string) -> int {
    hash: u32 = 2166136261;

    for name {
        hash = (hash ^ lower(it)) * FNV_PRIME;
    }

    return cast(int) (hash & (HEADER_TABLE_SIZE - 1));
}

// An open-addressing table of Header_Name values, built at compile time.
make_header_table :: () -> [HEADER_TABLE_SIZE] u8 {
    table: [HEADER_TABLE_SIZE] u8;

    for 1..HEADER_NAME_COUNT - 1 {
        slot := header_hash(HEADER_NAMES[it]);

        while table[slot] != 0 slot = (slot + 1) & (HEADER_TABLE_SIZE - 1);

        table[slot] = cast(u8) it;
    }

    return table;
}

header_table :: #run make_header_table();

#scope_export

// The id of a well-known header name, matched without regard to case; .UNKNOWN otherwise.
//
// ```jai
// assert(lookup_header_name("Content-Type") == .CONTENT_TYPE);
// assert(lookup_header_name("content-type") == .CONTENT_TYPE); // any case
// assert(lookup_header_name("X-Mine") == .UNKNOWN);
// ```
lookup_header_name :: (name: string) -> Header_Name {
    if name.count < 2 || name.count > 32 return .UNKNOWN;

    slot := header_hash(name);

    while true {
        entry := header_table[slot];

        if entry == 0 return .UNKNOWN;

        candidate := HEADER_NAMES[entry];

        if candidate.count == name.count && equal_nocase(candidate, name) return cast(Header_Name) entry;

        slot = (slot + 1) & (HEADER_TABLE_SIZE - 1);
    }

    return .UNKNOWN;
}

// One header field line. `name` keeps the spelling on the wire; `id` says which well-known
// header it is (.UNKNOWN for others). `value` has no leading or trailing blanks. Strings of a
// parsed head point into the parser's buffer.
//
// ```jai
// field := Header_Field.{ name = "content-length", value = "12" };
//
// assert(field.id == .UNKNOWN); // set by whoever knows it: the parser, or `lookup_header_name`
// field.id = lookup_header_name(field.name);
// assert(field.id == .CONTENT_LENGTH);
// ```
Header_Field :: struct {
    name: string;
    value: string;
    id: Header_Name = .UNKNOWN;
}

// The first header called `name` (any case); `found` says whether there was one.
//
// ```jai
// headers := Header_Field.[
//     .{ name = "Host", value = "example.com" },
//     .{ name = "X-Mine", value = "1" },
// ];
//
// value, found := find_header(headers, "host"); // any case
// assert(found && value == "example.com");
//
// _, found = find_header(headers, "Accept");
// assert(!found);
// ```
find_header :: (headers: [] Header_Field, name: string) -> value: string, found: bool {
    id := lookup_header_name(name);

    for headers {
        if id != .UNKNOWN {
            if it.id == id || (it.id == .UNKNOWN && equal_nocase(it.name, name)) return it.value, true;
        } else if equal_nocase(it.name, name) {
            return it.value, true;
        }
    }

    return "", false;
}

// The first header whose `id` is `id`, as the value and whether there was one. This is the quick form for well-known headers:
// it compares ids, not strings. `found` is false when there is none and the value is then `""`.
//
// ```jai
// headers := Header_Field.[
//     .{ name = "Host", value = "example.com", id = .HOST },
//     .{ name = "X-Custom", value = "padded" },
// ];
//
// value, found := find_header(headers, .HOST);
// assert(found && value == "example.com");
//
// _, found = find_header(headers, .CONTENT_TYPE);
// assert(!found);
// ```
find_header :: (headers: [] Header_Field, id: Header_Name) -> value: string, found: bool {
    for headers {
        if it.id == id return it.value, true;
    }

    return "", false;
}

// True when a comma-separated header value (Connection, Upgrade, Accept-Encoding...) lists
// `token`, compared without regard to case. Parameters after `;` are ignored.
//
// ```jai
// assert(has_token("keep-alive, Upgrade", "upgrade")); // any case
// assert(has_token("gzip;q=0.5, br", "gzip")); // parameters are ignored
// assert(!has_token("keep-alive", "close"));
// assert(!has_token("upgrades", "upgrade")); // whole tokens only
// ```
has_token :: (value: string, token: string) -> bool {
    i := 0;

    while i <= value.count {
        end := i;

        while end < value.count && value[end] != #char "," end += 1;

        start := i;
        stop := end;

        while start < stop && is_ows(value[start]) start += 1;
        while stop > start && is_ows(value[stop - 1]) stop -= 1;

        item := slice(value, start, stop - start);
        semi := find_byte(item.data, 0, item.count, #char ";");

        if semi >= 0 {
            item = slice(item, 0, semi);

            while item.count > 0 && is_ows(item[item.count - 1]) item.count -= 1;
        }

        if equal_nocase(item, token) return true;

        i = end + 1;
    }

    return false;
}

// Why the parser refused a message, one value per rule it enforces. The comments give the status a server answers with
// (`error_status` returns the same number). The kind is in `Parser.error` after an `.ERROR` event, and a failed parser stays failed.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// // An HTTP/1.1 request without a Host header.
// text := "GET / HTTP/1.1\r\n\r\n";
// _, event := parse(*parser, .{ text.count, text.data });
//
// assert(event.kind == .ERROR);
// assert(parser.error.kind == .MISSING_HOST);
// assert(error_status(parser.error.kind) == 400);
// ```
Parse_Error_Kind :: enum u8 {
    NONE;
    BAD_START_LINE; // 400: not `METHOD target HTTP/1.x` (or a status line)
    BAD_METHOD; // 400
    BAD_TARGET; // 400: bytes a target may not hold, or a form the method does not allow
    BAD_VERSION; // 400: not shaped like HTTP/d.d
    VERSION_NOT_SUPPORTED; // 505: HTTP/0.9, HTTP/2, HTTP/1.2...
    BAD_STATUS; // 400: a response status that is not 100-599
    BAD_LINE_ENDING; // 400: a bare LF, or a CR not followed by LF
    BAD_HEADER_NAME; // 400: not a token, or no colon
    WHITESPACE_BEFORE_COLON; // 400
    OBS_FOLD; // 400: a header line starting with SP or HTAB
    BAD_HEADER_VALUE; // 400: control bytes in a value
    MISSING_HOST; // 400: an HTTP/1.1 request without Host
    DUPLICATE_HOST; // 400
    BAD_CONTENT_LENGTH; // 400: not 1*DIGIT, or too big for 63 bits
    DUPLICATE_CONTENT_LENGTH; // 400
    CONTENT_LENGTH_WITH_TRANSFER_ENCODING; // 400: request smuggling
    BAD_TRANSFER_ENCODING; // 400: empty, repeated chunked, or chunked not last in a request
    UNSUPPORTED_TRANSFER_ENCODING; // 501: a request coding that is not deflate, gzip or chunked
    BAD_EXPECT; // 417: an expectation other than 100-continue
    BAD_CHUNK; // 400: chunk size, extension or framing
    CHUNK_SIZE_OVERFLOW; // 400: more than 63 bits of chunk size
    BAD_TRAILER; // 400
    URI_TOO_LONG; // 414: the request line is over max_line_size
    HEADERS_TOO_LARGE; // 431: a header line or the head is over its limit
    TOO_MANY_HEADERS; // 431
    BODY_TOO_LARGE; // 413
    DATA_AFTER_CLOSE; // 400: bytes after a message that ends the connection
    UNEXPECTED_EOF; // 400: the connection closed inside a message
}

// Why parsing stopped. `message` is a static string.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// text := "GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n";
// _, event := parse(*parser, .{ text.count, text.data });
//
// assert(event.kind == .ERROR);
// assert(parser.error.kind == .DUPLICATE_HOST);
// assert(parser.error.message.count > 0);
// ```
Parse_Error :: struct {
    kind: Parse_Error_Kind;
    message: string;
    offset: int; // bytes of the current message consumed before the fault
}

// The status code a server answers with for an error kind.
//
// ```jai
// assert(error_status(.BAD_METHOD) == 400);
// assert(error_status(.URI_TOO_LONG) == 414);
// assert(error_status(.TOO_MANY_HEADERS) == 431);
// assert(error_status(.VERSION_NOT_SUPPORTED) == 505);
// ```
error_status :: (kind: Parse_Error_Kind) -> int {
    if kind == {
        case .NONE; return 200;
        case .VERSION_NOT_SUPPORTED; return 505;
        case .UNSUPPORTED_TRANSFER_ENCODING; return 501;
        case .BAD_EXPECT; return 417;
        case .URI_TOO_LONG; return 414;
        case .HEADERS_TOO_LARGE; return 431;
        case .TOO_MANY_HEADERS; return 431;
        case .BODY_TOO_LARGE; return 413;
        case; // Other members deliberately do nothing.
    }

    return 400;
}

// Limits on what the parser accepts. A message over a limit is refused with the kind that maps to
// the status the limit names.
//
// ```jai
// limits := Limits.{ max_headers = 1 }; // everything else keeps its default
// assert(limits.max_line_size == 8192);
//
// parser: Parser;
// init(*parser, .REQUEST, limits);
// defer free(*parser);
//
// text := "GET / HTTP/1.1\r\nHost: a\r\nAccept: */*\r\n\r\n";
// _, event := parse(*parser, .{ text.count, text.data });
//
// assert(event.kind == .ERROR);
// assert(parser.error.kind == .TOO_MANY_HEADERS);
// ```
Limits :: struct {
    max_line_size := 8192; // the request line (414) or one header line (431), bytes, CRLF excluded
    max_head_size := 65536; // the request line and headers together (431)
    max_headers := 100; // header lines (431)
    max_trailer_size := 8192; // all trailer lines together (431)
    max_chunk_extension := 1024; // bytes after the chunk size on its line (400)
    max_body_size: s64 = 16 * 1024 * 1024; // decoded body bytes; -1 for no limit (413)
    require_host := true; // an HTTP/1.1 request needs exactly one Host (RFC 9112 3.2)
    skip_leading_empty_lines := true; // ignore CRLFs before the start line (RFC 9112 2.2 asks it of servers; clients benefit too)
    scalar_scan: bool; // use the byte-at-a-time scans, not the vector ones; the results are the same
}

// Whether a `Parser` reads requests (as a server does) or responses (as a client does). Set once by `init`.
//
// ```jai
// requests: Parser;
// init(*requests, .REQUEST);
// defer free(*requests);
//
// responses: Parser;
// init(*responses, .RESPONSE);
// defer free(*responses);
//
// assert(requests.kind == .REQUEST && responses.kind == .RESPONSE);
// ```
Parser_Kind :: enum u8 {
    REQUEST;
    RESPONSE;
}

// The head of a message, filled in when the HEAD event is returned and valid until the next
// message's head begins.
//
// ```jai
// parser: Parser;
// init(*parser, .RESPONSE);
// defer free(*parser);
//
// text := "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nX-Mine: 1\r\n\r\n";
// _, event := parse(*parser, .{ text.count, text.data });
//
// head := parser.head;
// assert(event.kind == .HEAD);
// assert(head.status == 404 && head.reason == "Not Found");
// assert(head.version == .HTTP_1_1 && head.keep_alive);
// assert(head.body == .NONE);
//
// value, found := find_header(head.headers, "x-mine");
// assert(found && value == "1");
// ```
Head :: struct {
    // Requests
    method: Method;
    method_text: string;
    target: string;
    target_form: Target_Form;

    // Responses
    status: int;
    reason: string;
    informational: bool; // 1xx other than 101: a final response follows

    version: Version;
    headers: [] Header_Field;
    codings: [] Transfer_Coding; // the Transfer-Encoding codings in order, or empty; valid with the head

    // How the body is delimited and what the connection should do afterwards.
    body: Body_Kind;
    content_length: s64; // for .LENGTH; also set for a HEAD response or 304 that names one (else -1)
    keep_alive: bool; // the connection may carry another message afterwards
    expect_continue: bool; // a request with a body that waits for `100 Continue` (RFC 9110 10.1.1)
    upgrade: bool; // Connection: upgrade with an Upgrade header
}

// What `parse` found. Loop on the event, not on the number of bytes used: `HEAD` and `END` can come with none. The comments
// say where the data of each kind lives.
//
// ```jai
// parser: Parser;
// init(*parser, .RESPONSE);
// defer free(*parser);
//
// text := "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello";
// data: [] u8 = .{ text.count, text.data };
//
// kinds: [..] Event_Kind;
// defer array_free(kinds);
//
// body: [..] u8;
// defer array_free(body);
//
// while true {
//     used, event := parse(*parser, data);
//     data = advance(data, used);
//     array_add(*kinds, event.kind);
//
//     if event.kind == .BODY array_add(*body, ..event.data);
//     if event.kind == .END || event.kind == .NEED_MORE || event.kind == .ERROR break;
// }
//
// assert(kinds.count == 3 && kinds[0] == .HEAD && kinds[1] == .BODY && kinds[2] == .END);
// assert(parser.head.status == 200);
// assert(string.{ body.count, body.data } == "hello");
// ```
Event_Kind :: enum u8 {
    NEED_MORE; // all of the input was used; give more
    HEAD; // parser.head is filled in
    BODY; // event.data is a piece of the body (a slice of the caller's input)
    END; // the message is complete (parser.trailers holds chunked trailers)
    SWITCHED; // 101 or a CONNECT tunnel: the rest of the stream is not HTTP
    CLOSED; // parse_eof: the connection ended between messages
    ERROR; // parser.error says why; the parser stays failed
}

// One result of `parse`: its `kind` and, for `.BODY`, `data`, a slice of the input that was handed to `parse` (not a copy), so it
// is valid only as long as that input is. For the other kinds `data` is empty.
//
// ```jai
// parser: Parser;
// init(*parser, .REQUEST);
// defer free(*parser);
//
// text := "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 2\r\n\r\nhi";
// data: [] u8 = .{ text.count, text.data };
//
// while true {
//     used, event := parse(*parser, data);
//     data = advance(data, used);
//
//     if event.kind == .BODY {
//         // A slice of `text`, not a copy.
//         assert(string.{ event.data.count, event.data.data } == "hi");
//         assert(event.data.data >= text.data && event.data.data < text.data + text.count);
//     } else {
//         assert(event.data.count == 0);
//     }
//
//     if event.kind == .END break;
// }
// ```
Event :: struct {
    kind: Event_Kind;
    data: [] u8;
}
